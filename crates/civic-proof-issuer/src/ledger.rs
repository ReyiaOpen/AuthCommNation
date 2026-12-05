//! The issuer's record of who holds a pseudonym, and the rules it enforces on them.
//!
//! The rules:
//!
//! * **One pseudonym at a time.** A person gets at most one credential per calendar
//!   month, and a credential is valid only in its month.
//! * **A pseudonym can be changed once a month.** A change takes effect with the
//!   next month's credential, never inside a month.
//! * **Three pseudonyms a year.** Counted per person and calendar year.
//!
//! Issuance is blind, so the issuer cannot see which pseudonym a credential carries.
//! It keeps people to the rules through the tag each wallet shows when it renews
//! (see `civic_proof_core::renewal`): the tag stays the same for as long as the
//! pseudonym does. A wallet that changes pseudonym without asking is found out at
//! its next renewal, when the change is counted or, past the limit, refused.
//!
//! What is kept per person: the calendar year and how many pseudonyms it has seen,
//! the issuer's own random part of the current pseudonym, the current pseudonym's
//! tag toward this issuer, a hash of the renewal token, and the month last issued.
//! No commitments, no signatures, and nothing that relates to a tag shown elsewhere.

use civic_proof_core::renewal::{verify_renewal_proof, RenewalEvidence};
use civic_proof_core::{b64, claims, Date, IssuanceRequest, IssuanceResponse, IssuerSigningKey, ProofObject};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

/// How many pseudonyms a person may start in one calendar year.
pub const DEFAULT_PSEUDONYMS_PER_YEAR: u32 = 3;

/// Why a request was refused. Each has a stable code for clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The renewal token is unknown, or was replaced by a later sign-in.
    UnknownToken,
    /// The challenge is unknown or was already used.
    BadChallenge,
    /// The renewal proof does not verify, or was not made with the latest credential.
    BadProof,
    /// The person has used all pseudonyms allowed this year.
    PseudonymLimit,
    /// The enrollment period is over: the person has to sign in again.
    SignInAgain,
    /// Credentials for this month and the next have already been issued.
    UpToDate,
    /// The issuance request is malformed.
    BadRequest,
}

impl Refusal {
    /// Stable machine-readable code.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::UnknownToken => "unknown_token",
            Refusal::BadChallenge => "bad_challenge",
            Refusal::BadProof => "bad_proof",
            Refusal::PseudonymLimit => "pseudonym_limit",
            Refusal::SignInAgain => "sign_in_again",
            Refusal::UpToDate => "up_to_date",
            Refusal::BadRequest => "invalid_request",
        }
    }

    /// What to tell the person.
    pub fn message(self) -> &'static str {
        match self {
            Refusal::UnknownToken => "This wallet is not enrolled here, or a later sign-in replaced it. Sign in again.",
            Refusal::BadChallenge => "The renewal challenge is unknown or was already used. Start the renewal again.",
            Refusal::BadProof => "The renewal proof was not made with this wallet's latest credential.",
            Refusal::PseudonymLimit => "All pseudonyms allowed for this year have been used. The next one becomes available in January.",
            Refusal::SignInAgain => "The enrollment period has ended. Sign in again to continue.",
            Refusal::UpToDate => "Credentials for this month and the next have already been issued.",
            Refusal::BadRequest => "The issuance request is malformed.",
        }
    }
}

/// What a wallet sends to renew.
#[derive(Clone, Copy)]
pub struct Renewal<'a> {
    /// The wallet's renewal token.
    pub token: &'a str,
    /// The challenge the issuer handed out for this renewal.
    pub challenge: &'a str,
    /// The renewal proof over that challenge, made with the latest credential.
    pub proof: &'a ProofObject,
    /// The blind commitment for the next credential.
    pub request: &'a IssuanceRequest,
    /// Start a new pseudonym with the next credential.
    pub change_pseudonym: bool,
}

/// A credential issued, with what the wallet needs to know about its standing.
#[derive(Debug)]
pub struct Issued {
    /// The issuer's response, to complete the credential with.
    pub response: IssuanceResponse,
    /// Pseudonyms the person has started this calendar year, including this one.
    pub pseudonyms_used: u32,
    /// Pseudonyms a person may start per calendar year.
    pub pseudonyms_max: u32,
    /// Last day of the enrollment period; after it the person signs in again.
    pub eligible_until: Date,
}

/// Where a person stands after signing in again with a wallet that kept its pseudonym.
#[derive(Debug, PartialEq, Eq)]
pub struct Standing {
    /// Pseudonyms the person has started this calendar year, including the current one.
    pub pseudonyms_used: u32,
    /// Pseudonyms a person may start per calendar year.
    pub pseudonyms_max: u32,
    /// Last day of the new enrollment period.
    pub eligible_until: Date,
}

struct Person {
    year: u16,
    pseudonyms: u32,
    /// The issuer's part of the current pseudonym's secret.
    entropy: String,
    /// The current pseudonym's tag toward this issuer, once a renewal has shown it.
    tag: Option<String>,
    token: [u8; 32],
    eligible_until: Date,
    /// First day of the latest month a credential was issued for.
    last_month: Date,
    /// The latest issuance, kept so that a wallet whose connection dropped can ask again.
    last: ([u8; 32], IssuanceResponse),
    challenge: Option<String>,
}

/// All people enrolled at this issuer.
pub struct Ledger {
    max_per_year: u32,
    people: HashMap<[u8; 32], Person>,
    by_token: HashMap<[u8; 32], [u8; 32]>,
}

fn hash(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("system randomness");
    b64::encode(bytes)
}

impl Ledger {
    pub fn new(max_per_year: u32) -> Self {
        Self {
            max_per_year: max_per_year.max(1),
            people: HashMap::new(),
            by_token: HashMap::new(),
        }
    }

    /// A person has signed in with the identity provider and is eligible. Starts a
    /// new pseudonym for them and returns its first credential and a renewal token.
    ///
    /// This is the sign-in of a wallet that holds no pseudonym of this person: a
    /// first enrollment, or a new device after the old one was lost, and its part of
    /// the old pseudonym's secret with it. A wallet that still has its pseudonym
    /// uses [`Ledger::extend`] instead. If a credential was already
    /// issued for the current month, the new pseudonym begins next month, so that
    /// the person never holds two valid ones.
    pub fn enroll(&mut self, subject: [u8; 32], request: &IssuanceRequest, today: Date, key: &IssuerSigningKey) -> Result<(Issued, String), Refusal> {
        let this_month = today.month_period().0;
        let (year, used, starts) = match self.people.get(&subject) {
            Some(person) => {
                let starts = if person.last_month >= this_month {
                    person.last_month.next_month()
                } else {
                    this_month
                };
                let used = if person.year == starts.year() { person.pseudonyms } else { 0 };
                (starts.year(), used, starts)
            }
            None => (this_month.year(), 0, this_month),
        };
        if used >= self.max_per_year {
            return Err(Refusal::PseudonymLimit);
        }
        let (valid_from, valid_until) = starts.month_period();
        let response = key
            .issue(request, claims::DK_CPR_REGISTERED, valid_from, valid_until)
            .map_err(|_| Refusal::BadRequest)?;

        let token = random_token();
        if let Some(previous) = self.people.get(&subject) {
            self.by_token.remove(&previous.token);
        }
        self.by_token.insert(hash(&token), subject);
        let eligible_until = today.yearly_period().1;
        self.people.insert(
            subject,
            Person {
                year,
                pseudonyms: used + 1,
                entropy: response.nym_entropy.clone(),
                tag: None,
                token: hash(&token),
                eligible_until,
                last_month: valid_from,
                last: (hash(&request.commitment), response.clone()),
                challenge: None,
            },
        );
        let issued = Issued {
            response,
            pseudonyms_used: used + 1,
            pseudonyms_max: self.max_per_year,
            eligible_until,
        };
        Ok((issued, token))
    }

    /// A person has signed in again, and their wallet still holds its pseudonym:
    /// the enrollment period starts afresh and nothing is issued. The wallet goes on
    /// renewing as before, so a pseudonym outlives the yearly sign-in and does not
    /// count again.
    ///
    /// `token` has to be the renewal token of this very person's current wallet.
    /// Anything else is [`Refusal::UnknownToken`], and the caller falls back to
    /// [`Ledger::enroll`], which starts a new pseudonym.
    pub fn extend(&mut self, subject: [u8; 32], token: &str, today: Date) -> Result<Standing, Refusal> {
        if self.by_token.get(&hash(token)) != Some(&subject) {
            return Err(Refusal::UnknownToken);
        }
        let max = self.max_per_year;
        let person = self.people.get_mut(&subject).ok_or(Refusal::UnknownToken)?;
        person.eligible_until = today.yearly_period().1;
        Ok(Standing {
            // Carried into a new calendar year, the pseudonym is that year's first.
            pseudonyms_used: if person.year == today.year() { person.pseudonyms } else { 1 },
            pseudonyms_max: max,
            eligible_until: person.eligible_until,
        })
    }

    /// Hands a wallet a fresh challenge to make its renewal proof over.
    pub fn challenge(&mut self, token: &str) -> Result<String, Refusal> {
        let person = self.person_mut(token)?;
        let challenge = random_token();
        person.challenge = Some(challenge.clone());
        Ok(challenge)
    }

    /// Issues a wallet's next monthly credential.
    ///
    /// `change_pseudonym` asks for the next credential to start a new pseudonym. The
    /// holder then commits to a fresh secret and the issuer adds a fresh part of its
    /// own; otherwise both reuse theirs and the pseudonym continues.
    pub fn renew(&mut self, renewal: &Renewal<'_>, today: Date, key: &IssuerSigningKey) -> Result<Issued, Refusal> {
        let Renewal {
            token,
            challenge,
            proof,
            request,
            change_pseudonym,
        } = *renewal;
        let max = self.max_per_year;
        let person = self.person_mut(token)?;
        if person.challenge.as_deref() != Some(challenge) {
            return Err(Refusal::BadChallenge);
        }
        let RenewalEvidence { tag, valid_from, .. } = verify_renewal_proof(challenge, proof, key).map_err(|_| Refusal::BadProof)?;
        if valid_from != person.last_month {
            return Err(Refusal::BadProof);
        }

        // The month to issue: the current one if the wallet has none for it yet,
        // otherwise the next. Never further ahead.
        let this_month = today.month_period().0;
        let target = if person.last_month < this_month {
            this_month
        } else {
            person.last_month.next_month()
        };
        if target > this_month.next_month() {
            // Already issued. If this is the same request again, the wallet lost the
            // answer: give it once more instead of locking the wallet out.
            return match &person.last {
                (commitment, response) if *commitment == hash(&request.commitment) => Ok(Issued {
                    response: response.clone(),
                    pseudonyms_used: person.pseudonyms,
                    pseudonyms_max: max,
                    eligible_until: person.eligible_until,
                }),
                _ => Err(Refusal::UpToDate),
            };
        }
        if target > person.eligible_until {
            return Err(Refusal::SignInAgain);
        }

        let mut year = person.year;
        let mut used = person.pseudonyms;
        // Is this still the pseudonym the wallet had at its last renewal? If not, it
        // changed without asking, and that change counts like any other, in the year
        // it was made.
        let mut known_tag = Some(tag.clone());
        if person.tag.as_ref().is_some_and(|known| *known != tag) {
            if used >= max {
                return Err(Refusal::PseudonymLimit);
            }
            used += 1;
        }
        // A new calendar year starts a new count. Its first pseudonym is the one
        // carried into it, or the new one if the change falls on the turn of the year.
        if target.year() != year {
            year = target.year();
            used = 0;
        }
        if change_pseudonym {
            if used >= max {
                return Err(Refusal::PseudonymLimit);
            }
            used += 1;
            known_tag = None; // the new pseudonym's tag shows at its first renewal
        } else {
            used = used.max(1);
        }

        let (from, until) = target.month_period();
        let response = if change_pseudonym {
            key.issue(request, claims::DK_CPR_REGISTERED, from, until)
        } else {
            key.reissue(request, claims::DK_CPR_REGISTERED, from, until, &person.entropy)
        }
        .map_err(|_| Refusal::BadRequest)?;

        person.challenge = None;
        person.year = year;
        person.pseudonyms = used;
        person.tag = known_tag;
        person.entropy = response.nym_entropy.clone();
        person.last_month = from;
        person.last = (hash(&request.commitment), response.clone());
        Ok(Issued {
            response,
            pseudonyms_used: used,
            pseudonyms_max: max,
            eligible_until: person.eligible_until,
        })
    }

    fn person_mut(&mut self, token: &str) -> Result<&mut Person, Refusal> {
        let subject = self.by_token.get(&hash(token)).ok_or(Refusal::UnknownToken)?;
        self.people.get_mut(subject).ok_or(Refusal::UnknownToken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use civic_proof_core::credential::{begin_issuance, begin_renewal, finish_issuance};
    use civic_proof_core::renewal::create_renewal_proof;
    use civic_proof_core::trust::{TrustPolicy, TrustedIssuer};
    use civic_proof_core::{create_lasting_proof, create_proof, Credential};

    const ANNA: [u8; 32] = [1; 32];
    const DANA: [u8; 32] = [2; 32];

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    struct World {
        key: IssuerSigningKey,
        policy: TrustPolicy,
        ledger: Ledger,
    }

    /// A wallet: what a client keeps.
    #[derive(Debug)]
    struct Wallet {
        token: String,
        credentials: Vec<Credential>,
    }

    impl World {
        fn new() -> Self {
            let key = IssuerSigningKey::from_seed("issuer.example", "k1", &[3u8; 32]).unwrap();
            let policy = TrustPolicy {
                version: 1,
                issuers: vec![TrustedIssuer {
                    id: "issuer.example".into(),
                    name: "Test".into(),
                    jurisdiction: "DK".into(),
                    demo: true,
                    claims: vec![claims::DK_CPR_REGISTERED.into()],
                    keys: vec![key.public_key_entry()],
                }],
                resolvers: vec![],
                receipt_keys: vec![],
            };
            Self {
                key,
                policy,
                ledger: Ledger::new(DEFAULT_PSEUDONYMS_PER_YEAR),
            }
        }

        fn enroll(&mut self, who: [u8; 32], today: &str) -> Result<(Wallet, Issued), Refusal> {
            let (request, state) = begin_issuance().unwrap();
            let (issued, token) = self.ledger.enroll(who, &request, d(today), &self.key)?;
            let credential = finish_issuance(&state, &issued.response, &self.policy).unwrap();
            Ok((
                Wallet {
                    token,
                    credentials: vec![credential],
                },
                issued,
            ))
        }

        /// What a wallet does to renew. `honest` false: it says it keeps its pseudonym
        /// but commits to a new secret.
        fn renew(&mut self, wallet: &mut Wallet, today: &str, change: bool, honest: bool) -> Result<Issued, Refusal> {
            let latest = wallet.credentials.last().unwrap();
            let challenge = self.ledger.challenge(&wallet.token)?;
            let proof = create_renewal_proof(&challenge, latest, &self.policy).unwrap();
            let (request, state) = if change || !honest {
                begin_issuance().unwrap()
            } else {
                begin_renewal(latest).unwrap()
            };
            let renewal = Renewal {
                token: &wallet.token,
                challenge: &challenge,
                proof: &proof,
                request: &request,
                change_pseudonym: change,
            };
            let issued = self.ledger.renew(&renewal, d(today), &self.key)?;
            wallet.credentials.push(finish_issuance(&state, &issued.response, &self.policy).unwrap());
            Ok(issued)
        }

        /// The pseudonym's lasting tag on some platform, as shown by a credential.
        fn profile(&self, credential: &Credential) -> String {
            create_lasting_proof("hello", credential, &self.policy, credential.valid_from, "dating.example")
                .unwrap()
                .nym
        }
    }

    #[test]
    fn one_credential_a_month_and_the_pseudonym_continues() {
        let mut w = World::new();
        let (mut anna, first) = w.enroll(ANNA, "2026-12-04").unwrap();
        assert_eq!((first.response.valid_from, first.response.valid_until), (d("2026-12-01"), d("2026-12-31")));
        assert_eq!((first.pseudonyms_used, first.pseudonyms_max, first.eligible_until), (1, 3, d("2027-03-31")));

        // Late in December the wallet fetches January's credential ahead of time ...
        let january = w.renew(&mut anna, "2026-12-28", false, true).unwrap();
        assert_eq!((january.response.valid_from, january.response.valid_until), (d("2027-01-01"), d("2027-01-31")));
        // ... and there is nothing further to fetch until January.
        assert_eq!(w.renew(&mut anna, "2026-12-29", false, true).unwrap_err(), Refusal::UpToDate);
        let february = w.renew(&mut anna, "2027-01-20", false, true).unwrap();
        assert_eq!(february.response.valid_from, d("2027-02-01"));
        assert_eq!(february.pseudonyms_used, 1, "carried into the new year, the pseudonym is its first");

        // One pseudonym throughout: the same lasting tag from all three credentials.
        let tags: Vec<String> = anna.credentials.iter().map(|c| w.profile(c)).collect();
        assert!(tags.iter().all(|tag| *tag == tags[0]));
        // And only one credential is valid on any day.
        let valid_on = |day: &str| {
            anna.credentials
                .iter()
                .filter(|c| create_proof("x", c, &w.policy, d(day), None).is_ok())
                .count()
        };
        for day in ["2026-12-04", "2026-12-31", "2027-01-01", "2027-01-31", "2027-02-01", "2027-02-28"] {
            assert_eq!(valid_on(day), 1, "{day}");
        }
        assert_eq!(valid_on("2027-03-01"), 0);
    }

    #[test]
    fn a_wallet_left_unused_picks_up_in_the_current_month() {
        let mut w = World::new();
        let (mut anna, _) = w.enroll(ANNA, "2026-12-04").unwrap();
        // Not opened again until late February: the renewal proof comes from an expired credential.
        let issued = w.renew(&mut anna, "2027-02-20", false, true).unwrap();
        assert_eq!(issued.response.valid_from, d("2027-02-01"));
        assert_eq!(w.profile(&anna.credentials[0]), w.profile(&anna.credentials[1]));
        // After the enrollment period a new sign-in is needed.
        w.renew(&mut anna, "2027-02-21", false, true).unwrap();
        assert_eq!(w.renew(&mut anna, "2027-04-02", false, true).unwrap_err(), Refusal::SignInAgain);
    }

    #[test]
    fn a_pseudonym_can_be_changed_from_the_next_month_three_a_year() {
        let mut w = World::new();
        let (mut anna, _) = w.enroll(ANNA, "2027-01-10").unwrap();
        let first = w.profile(&anna.credentials[0]);

        // Asked for in January, the change takes effect in February. January stays as it is.
        let second = w.renew(&mut anna, "2027-01-15", true, true).unwrap();
        assert_eq!((second.response.valid_from, second.pseudonyms_used), (d("2027-02-01"), 2));
        assert_ne!(w.profile(&anna.credentials[1]), first);
        assert_eq!(w.profile(&anna.credentials[0]), first);

        let third = w.renew(&mut anna, "2027-02-10", true, true).unwrap();
        assert_eq!(third.pseudonyms_used, 3);
        // A fourth this year is refused. The wallet can still renew the one it has.
        assert_eq!(w.renew(&mut anna, "2027-03-10", true, true).unwrap_err(), Refusal::PseudonymLimit);
        let april = w.renew(&mut anna, "2027-03-10", false, true).unwrap();
        assert_eq!((april.response.valid_from, april.pseudonyms_used), (d("2027-04-01"), 3));
        assert_eq!(w.profile(anna.credentials.last().unwrap()), w.profile(&anna.credentials[2]));

        // Other people are not affected by Anna's count.
        let (_, dana) = w.enroll(DANA, "2027-03-10").unwrap();
        assert_eq!(dana.pseudonyms_used, 1);
    }

    #[test]
    fn a_change_at_the_turn_of_the_year_is_the_new_years_first() {
        let mut w = World::new();
        let (mut anna, _) = w.enroll(ANNA, "2026-10-10").unwrap();
        w.renew(&mut anna, "2026-10-20", true, true).unwrap();
        assert_eq!(w.renew(&mut anna, "2026-11-20", true, true).unwrap().pseudonyms_used, 3);
        // All three of 2026 are used. A change asked for in December starts in January, and
        // the pseudonym it replaces never signs in 2027, so the new one is that year's first.
        let january = w.renew(&mut anna, "2026-12-20", true, true).unwrap();
        assert_eq!((january.response.valid_from, january.pseudonyms_used), (d("2027-01-01"), 1));
        assert_eq!(w.renew(&mut anna, "2027-01-20", true, true).unwrap().pseudonyms_used, 2);
        assert_eq!(w.renew(&mut anna, "2027-02-20", true, true).unwrap().pseudonyms_used, 3);
        // April lies past the enrollment period, so Anna signs in again first.
        assert_eq!(w.renew(&mut anna, "2027-03-20", true, true).unwrap_err(), Refusal::SignInAgain);
        assert_eq!(w.ledger.extend(ANNA, &anna.token, d("2027-03-20")).unwrap().pseudonyms_used, 3);
        assert_eq!(w.renew(&mut anna, "2027-03-20", true, true).unwrap_err(), Refusal::PseudonymLimit);
        assert_eq!(w.renew(&mut anna, "2027-03-20", false, true).unwrap().pseudonyms_used, 3);
    }

    #[test]
    fn a_wallet_that_changes_pseudonym_without_asking_is_found_out_at_the_next_renewal() {
        let mut w = World::new();
        let (mut anna, _) = w.enroll(ANNA, "2027-01-10").unwrap();
        w.renew(&mut anna, "2027-01-20", false, true).unwrap(); // February; the issuer now knows the tag
                                                                // March: claims to continue, but commits to a new secret. The issuer cannot see that yet.
        let sneaked = w.renew(&mut anna, "2027-02-20", false, false).unwrap();
        assert_eq!(sneaked.pseudonyms_used, 1);
        assert_ne!(w.profile(&anna.credentials[2]), w.profile(&anna.credentials[1]));
        // April: the tag it shows has changed, and the change is counted.
        assert_eq!(w.renew(&mut anna, "2027-03-20", false, true).unwrap().pseudonyms_used, 2);
        // Doing it again uses up the third ...
        w.renew(&mut anna, "2027-04-20", false, false).unwrap();
        assert_eq!(w.renew(&mut anna, "2027-05-20", false, true).unwrap().pseudonyms_used, 3);
        // ... and a further one gets a single month before the wallet is cut off for the year.
        w.renew(&mut anna, "2027-06-20", false, false).unwrap();
        assert_eq!(w.renew(&mut anna, "2027-07-20", false, true).unwrap_err(), Refusal::PseudonymLimit);
    }

    #[test]
    fn a_pseudonym_outlives_the_yearly_sign_in() {
        let mut w = World::new();
        let (mut anna, _) = w.enroll(ANNA, "2026-12-04").unwrap();
        let profile = w.profile(&anna.credentials[0]);
        for day in ["2026-12-28", "2027-01-28", "2027-02-27"] {
            w.renew(&mut anna, day, false, true).unwrap();
        }
        // The enrollment period ends with March. Nothing more is issued ...
        assert_eq!(w.renew(&mut anna, "2027-03-28", false, true).unwrap_err(), Refusal::SignInAgain);
        // ... until Anna signs in again. Her wallet shows its token, and nothing is issued for that.
        let standing = w.ledger.extend(ANNA, &anna.token, d("2027-04-03")).unwrap();
        assert_eq!(
            standing,
            Standing {
                pseudonyms_used: 1,
                pseudonyms_max: 3,
                eligible_until: d("2028-03-31")
            }
        );
        // The same wallet renews as before: same pseudonym, still the year's first.
        let april = w.renew(&mut anna, "2027-04-03", false, true).unwrap();
        assert_eq!((april.response.valid_from, april.pseudonyms_used), (d("2027-04-01"), 1));
        assert_eq!(w.profile(anna.credentials.last().unwrap()), profile);

        // The token works only for the person it belongs to, and only while it is current.
        let (dana, _) = w.enroll(DANA, "2027-04-03").unwrap();
        assert_eq!(w.ledger.extend(ANNA, &dana.token, d("2027-04-03")).unwrap_err(), Refusal::UnknownToken);
        assert_eq!(w.ledger.extend(DANA, "no-such-token", d("2027-04-03")).unwrap_err(), Refusal::UnknownToken);
        let old_token = anna.token.clone();
        w.enroll(ANNA, "2027-04-10").unwrap(); // a new device replaces the wallet
        assert_eq!(w.ledger.extend(ANNA, &old_token, d("2027-04-11")).unwrap_err(), Refusal::UnknownToken);
    }

    #[test]
    fn signing_in_again_starts_a_new_pseudonym_next_month_and_retires_the_old_wallet() {
        let mut w = World::new();
        let (mut old_wallet, _) = w.enroll(ANNA, "2027-05-04").unwrap();
        // The phone is lost. Anna signs in again from a new one, the same month.
        let (new_wallet, issued) = w.enroll(ANNA, "2027-05-20").unwrap();
        assert_eq!(
            (issued.response.valid_from, issued.pseudonyms_used),
            (d("2027-06-01"), 2),
            "never two valid at once"
        );
        assert_ne!(w.profile(&new_wallet.credentials[0]), w.profile(&old_wallet.credentials[0]));
        // Whoever has the old phone can use its credential until the month ends, and cannot renew it.
        assert_eq!(w.renew(&mut old_wallet, "2027-05-25", false, true).unwrap_err(), Refusal::UnknownToken);

        // A third sign-in is the year's last pseudonym; a fourth is refused until January.
        let (_, third) = w.enroll(ANNA, "2027-08-01").unwrap();
        assert_eq!((third.response.valid_from, third.pseudonyms_used), (d("2027-08-01"), 3));
        assert_eq!(w.enroll(ANNA, "2027-09-01").err(), Some(Refusal::PseudonymLimit));
        let (_, next_year) = w.enroll(ANNA, "2028-01-02").unwrap();
        assert_eq!(next_year.pseudonyms_used, 1);
    }

    fn renewal<'a>(token: &'a str, challenge: &'a str, proof: &'a ProofObject, request: &'a IssuanceRequest) -> Renewal<'a> {
        Renewal {
            token,
            challenge,
            proof,
            request,
            change_pseudonym: false,
        }
    }

    #[test]
    fn renewal_needs_the_token_a_fresh_challenge_and_the_latest_credential() {
        let mut w = World::new();
        let (anna, _) = w.enroll(ANNA, "2027-01-10").unwrap();
        let (mut dana, _) = w.enroll(DANA, "2027-01-10").unwrap();
        assert_eq!(w.ledger.challenge("not-a-token").unwrap_err(), Refusal::UnknownToken);

        let challenge = w.ledger.challenge(&anna.token).unwrap();
        let proof = create_renewal_proof(&challenge, &anna.credentials[0], &w.policy).unwrap();
        let (request, _) = begin_renewal(&anna.credentials[0]).unwrap();
        let today = d("2027-01-20");
        // Someone else's token, a stale challenge, or another person's credential: refused.
        assert_eq!(
            w.ledger.renew(&renewal(&dana.token, &challenge, &proof, &request), today, &w.key).unwrap_err(),
            Refusal::BadChallenge
        );
        assert_eq!(
            w.ledger
                .renew(&renewal(&anna.token, "old-challenge", &proof, &request), today, &w.key)
                .unwrap_err(),
            Refusal::BadChallenge
        );
        let danas = create_renewal_proof(&challenge, &dana.credentials[0], &w.policy).unwrap();
        // (Dana's credential is for the same month, so only the tag tells them apart: it is simply taken as Anna's.)
        assert!(w.ledger.renew(&renewal(&anna.token, &challenge, &danas, &request), today, &w.key).is_ok());
        // The challenge is spent.
        assert_eq!(
            w.ledger.renew(&renewal(&anna.token, &challenge, &proof, &request), today, &w.key).unwrap_err(),
            Refusal::BadChallenge
        );

        // A lost answer can be asked for again with the same request, and only with that.
        let issued = w.renew(&mut dana, "2027-01-20", false, true).unwrap();
        assert_eq!(issued.response.valid_from, d("2027-02-01"));
        let latest = dana.credentials.last().unwrap();
        let challenge = w.ledger.challenge(&dana.token).unwrap();
        let proof = create_renewal_proof(&challenge, latest, &w.policy).unwrap();
        let (other_request, _) = begin_renewal(latest).unwrap();
        assert_eq!(
            w.ledger
                .renew(&renewal(&dana.token, &challenge, &proof, &other_request), d("2027-01-21"), &w.key)
                .unwrap_err(),
            Refusal::UpToDate
        );
    }
}
