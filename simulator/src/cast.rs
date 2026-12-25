//! Who takes part: simulated characters, or real ones that logged in with the EVE SSO.

use crate::stand_ins::{fake_sso::FakeSso, fake_sso_keys::FAKE_SSO};
use eve_proof_of_identity::identity::{
    sso_keys::{rsa_keys_from_jwks, RsaKey},
    Character, CharacterId, Expected, GqProofs, ProofSystem, Role, SessionId,
};
use rand_core::OsRng;
use std::{cell::RefCell, collections::BTreeSet};

pub struct Cast {
    pub characters: Vec<Character>,
    pub client_id: String,
    /// The keys that everybody trusts: those of the EVE SSO or of the fake one, never both.
    pub trusted_keys: Vec<RsaKey>,
    tokens: Tokens,
    /// Every token that was handed out, to be able to check that none of them leaked.
    pub used_tokens: RefCell<BTreeSet<String>>,
}

enum Tokens {
    Simulated(FakeSso),
    /// In the same order as the characters.
    Real(Vec<String>),
}

impl Cast {
    pub fn simulated() -> Cast {
        // These IDs are too high to be real characters.
        let names = ["Alice", "Bobby", "Carol", "Mallory"];
        let characters = names.iter().zip(9_000_000_001..);
        let characters = characters.map(|(name, id)| Character { id, name: name.to_string() });
        let sso = FakeSso::new(FAKE_SSO);
        Cast {
            characters: characters.collect(),
            client_id: "simulated-client-id".into(),
            trusted_keys: vec![sso.public_key.clone()],
            tokens: Tokens::Simulated(sso),
            used_tokens: RefCell::default(),
        }
    }

    /// `jwks` is the key list of the EVE SSO. Fails if a token is not one we can use.
    pub fn real(
        jwks: &str,
        client_id: &str,
        tokens: Vec<String>,
        now: u64,
    ) -> Result<Cast, String> {
        let trusted_keys = rsa_keys_from_jwks(jwks)?;
        let characters = tokens
            .iter()
            .map(|token| read_token(token, &trusted_keys, client_id, now))
            .collect::<Result<_, _>>()?;
        let client_id = client_id.into();
        Ok(Cast {
            characters,
            client_id,
            trusted_keys,
            tokens: Tokens::Real(tokens),
            used_tokens: RefCell::default(),
        })
    }

    /// Real tokens are valid for 20 minutes, so they have to be replaced now and then.
    pub fn replace_token(&mut self, token: String, now: u64) -> Result<(), String> {
        let character = read_token(&token, &self.trusted_keys, &self.client_id, now)?;
        let index = self.characters.iter().position(|known| *known == character);
        match (&mut self.tokens, index) {
            (Tokens::Real(tokens), Some(index)) => tokens[index] = token,
            _ => return Err(format!("{} does not take part", character.name)),
        }
        Ok(())
    }

    /// The IDs of everyone who takes part.
    pub fn everyone(&self) -> BTreeSet<CharacterId> {
        self.characters.iter().map(|character| character.id).collect()
    }

    pub fn character(&self, id: CharacterId) -> Result<&Character, String> {
        let mut characters = self.characters.iter();
        characters.find(|character| character.id == id).ok_or(format!("no character {id}"))
    }

    /// The app of this character, ready to make and check proofs.
    pub fn proofs(&self, id: CharacterId, now: u64) -> Result<GqProofs, String> {
        let character = self.character(id)?;
        let token = match &self.tokens {
            Tokens::Simulated(sso) => sso.token(character, &self.client_id, now),
            Tokens::Real(tokens) => {
                let index = self.characters.iter().position(|known| known.id == id);
                tokens[index.expect("it was just found")].clone()
            }
        };
        self.used_tokens.borrow_mut().insert(token.clone());
        let (sso_keys, client_id) = (self.trusted_keys.clone(), self.client_id.clone());
        Ok(GqProofs { token, sso_keys, client_id })
    }
}

/// See whose token this is, by making a proof with it and checking that.
fn read_token(
    token: &str,
    keys: &[RsaKey],
    client_id: &str,
    now: u64,
) -> Result<Character, String> {
    let (token, sso_keys, client_id) = (token.into(), keys.to_vec(), client_id.into());
    let proofs = GqProofs { token, sso_keys, client_id };
    let (session, role) = (SessionId([0; 32]), Role::Member);
    let proof = proofs.prove(&session, role, &mut OsRng)?;
    let report = proofs.verify(&proof, &Expected { session, role, character: None }, now);
    if let Some(character) = report.accepted() {
        return Ok(character.clone());
    }
    let problems = report.checks.iter().filter(|line| !line.passed);
    let problems: Vec<_> = problems.map(|line| line.detail.as_str()).collect();
    Err(format!("this token is of no use: {}", problems.join("; ")))
}
