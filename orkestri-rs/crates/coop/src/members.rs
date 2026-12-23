//! Who may come in. An invite is a link that works once, for 24 hours; its first use makes a member with a secret of its
//! own and ends the invite, so a link read by someone else afterwards opens nothing.
use crate::channel::{Secret, secret};
use crate::policy::Caps;
use crate::random;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const INVITE_MS: u64 = 24 * 3600 * 1000;
pub const LINK: &str = "orkestri://coop/";

/// What an invite, and then its member, reaches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// The owner's other computer: every workspace, full control.
    Computer,
    /// The workspaces named, each with what may be done in it.
    Workspaces(BTreeMap<String, Caps>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Invite { secret: Secret, until: u64, scope: Scope }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member { secret: Secret, pub name: String, pub scope: Scope, pub since: u64, #[serde(default)] pub seen: u64,
    /// Which computer it is, as it says.
    #[serde(default)] pub computer: String }

impl Member {
    /// What it may do in `workspace`; None when it does not see it.
    pub fn caps(&self, workspace: &str) -> Option<Caps> {
        match &self.scope {
            Scope::Computer => Some(Caps::TOTAL),
            Scope::Workspaces(list) => list.get(workspace).copied(),
        }
    }
}

/// The host's book of invites and members, kept by the app in a file of its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book { invites: BTreeMap<String, Invite>, pub members: BTreeMap<String, Member> }

fn name_of() -> String {
    B64.encode(random::<12>())
}

/// What a link says.
#[derive(Clone, Debug, PartialEq)]
pub struct Door { pub id: String, pub secret: Secret, pub host: String, pub addresses: Vec<String>, pub beacon: String }

impl Door {
    pub fn link(&self) -> String {
        format!("{LINK}{}", B64.encode(json!([1, self.id, B64.encode(self.secret), self.host, self.addresses, self.beacon]).to_string()))
    }
    pub fn read(link: &str) -> Option<Door> {
        let v: Value = serde_json::from_slice(&B64.decode(link.trim().strip_prefix(LINK)?.trim_end_matches('/')).ok()?).ok()?;
        let text = |i: usize| Some(v[i].as_str()?.to_owned());
        (v[0] == 1).then_some(())?;
        Some(Door { id: text(1)?, secret: B64.decode(text(2)?).ok()?.try_into().ok()?, host: text(3)?,
            addresses: v[4].as_array()?.iter().map(|a| a.as_str().map(str::to_owned)).collect::<Option<_>>()?, beacon: text(5)? })
    }
}

impl Book {
    /// A new invite for `scope`: its id and secret, for a `Door`.
    pub fn invite(&mut self, now: u64, scope: Scope) -> (String, Secret) {
        self.invites.retain(|_, i| i.until > now);
        let (id, secret) = (format!("i{}", name_of()), secret());
        self.invites.insert(id.clone(), Invite { secret, until: now + INVITE_MS, scope });
        (id, secret)
    }

    /// The secret that opens the channel for `id`: a member's, or an invite's still good.
    pub fn secret_of(&self, id: &str, now: u64) -> Option<Secret> {
        self.members.get(id).map(|m| m.secret).or_else(|| self.invites.get(id).filter(|i| i.until > now).map(|i| i.secret))
    }

    /// Whether invite `id` was not used yet and is still good.
    pub fn waits(&self, id: &str, now: u64) -> bool { self.invites.get(id).is_some_and(|i| i.until > now) }
    /// An invite nobody was given.
    pub fn revoke(&mut self, id: &str) { self.invites.remove(id); }

    /// The members a new one of the owner's computers takes the place of: the same computer, let in before.
    pub fn before(&self, member: &str) -> Vec<String> {
        let Some(new) = self.members.get(member).filter(|m| !m.computer.is_empty() && m.scope == Scope::Computer) else { return vec![] };
        self.members.iter().filter(|(id, m)| *id != member && m.computer == new.computer && m.scope == Scope::Computer).map(|(id, _)| id.clone()).collect()
    }

    /// `id` proved its secret and calls itself `name`: its member's id, and a new secret when it came by an invite.
    pub fn enter(&mut self, id: &str, name: &str, computer: &str, now: u64) -> Option<(String, Option<Secret>)> {
        let name: String = name.chars().filter(|c| !c.is_control()).take(60).collect();
        let computer: String = computer.chars().filter(|c| c.is_ascii_hexdigit()).take(12).collect();
        if let Some(m) = self.members.get_mut(id) {
            m.seen = now;
            if !name.trim().is_empty() { m.name = name; }
            if !computer.is_empty() { m.computer = computer; }
            return Some((id.to_owned(), None));
        }
        let invite = self.invites.remove(id).filter(|i| i.until > now)?;
        let (member, secret) = (format!("m{}", name_of()), secret());
        self.members.insert(member.clone(), Member { secret, name, scope: invite.scope, since: now, seen: now, computer });
        Some((member, Some(secret)))
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.members.remove(id).is_some()
    }

    /// Nothing is shared and nobody may come in: the port stays closed for coop.
    pub fn is_empty(&self, now: u64) -> bool {
        self.members.is_empty() && self.invites.values().all(|i| i.until <= now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(caps: Caps) -> Scope { Scope::Workspaces([("w".to_owned(), caps)].into()) }

    #[test]
    fn an_invite_works_once_and_its_link_opens_nothing_after() {
        let mut book = Book::default();
        let (id, first) = book.invite(1000, one(Caps::SEE));
        assert_eq!(book.secret_of(&id, 2000), Some(first));
        let (member, own) = book.enter(&id, "Ana\n", "", 2000).unwrap();
        assert_ne!(own, Some(first), "a secret of its own");
        assert_eq!((book.secret_of(&member, 9e15 as u64), book.members[&member].name.as_str()), (own, "Ana"));
        assert_eq!((book.secret_of(&id, 2001), book.enter(&id, "Eva", "", 2001)), (None, None));
        assert_eq!((book.members[&member].caps("w"), book.members[&member].caps("outro")), (Some(Caps::SEE), None));
        assert_eq!(book.enter(&member, "Ana PC", "", 3000), Some((member.clone(), None)), "a member comes back");
        assert!(book.remove(&member) && book.secret_of(&member, 3001).is_none() && book.is_empty(3001));
    }

    #[test]
    fn an_invite_dies_after_a_day_even_between_the_handshake_and_the_entrance() {
        let mut book = Book::default();
        let (id, _) = book.invite(0, Scope::Computer);
        assert!(book.secret_of(&id, INVITE_MS - 1).is_some() && !book.is_empty(INVITE_MS - 1));
        assert!(book.secret_of(&id, INVITE_MS).is_none() && book.is_empty(INVITE_MS));
        assert_eq!(book.enter(&id, "x", "", INVITE_MS), None);
    }

    #[test]
    fn a_link_survives_the_trip_and_a_damaged_one_is_refused() {
        let door = Door { id: "i1".into(), secret: secret(), host: "PC da sala".into(), addresses: vec!["192.168.0.10:7787".into(), "https://a-b.trycloudflare.com".into()], beacon: "k".into() };
        let link = door.link();
        assert!(link.starts_with("orkestri://coop/") && !link[LINK.len()..].contains(['+', '/', '=']));
        assert_eq!(Door::read(&format!("  {link}\n")), Some(door));
        for bad in ["", LINK, "https://x.test", &link[..link.len() - 9], "orkestri://coop/W10"] { assert_eq!(Door::read(bad), None, "{bad}"); }
    }

    /// BUGS #647: the owner's computer paired again takes its own place; a person's link to a workspace is left alone.
    #[test]
    fn a_computer_paired_again_is_there_once() {
        let mut book = Book::default();
        let mut come = |scope: Scope, computer: &str| { let (id, _) = book.invite(0, scope); assert!(book.waits(&id, 1)); let m = book.enter(&id, "Note", computer, 1).unwrap().0; assert!(!book.waits(&id, 1)); m };
        let (first, _other, _guest, again) = (come(Scope::Computer, "aa"), come(Scope::Computer, "bb"), come(one(Caps::SEE), "aa"), come(Scope::Computer, "aa"));
        assert_eq!(book.before(&again), vec![first]);
        let (id, _) = book.invite(0, Scope::Computer);
        book.revoke(&id);
        assert!(!book.waits(&id, 1) && book.secret_of(&id, 1).is_none());
    }

    #[test]
    fn the_book_is_the_same_after_it_is_kept_and_read() {
        let mut book = Book::default();
        let (id, _) = book.invite(0, one(Caps::TOTAL));
        let (member, _) = book.enter(&id, "Ana", "", 1).unwrap();
        book.invite(5, Scope::Computer);
        let again: Book = serde_json::from_str(&serde_json::to_string(&book).unwrap()).unwrap();
        assert_eq!(again.members, book.members);
        assert_eq!(again.secret_of(&member, 9), book.secret_of(&member, 9));
        assert!(serde_json::from_str::<Book>("{}").unwrap().is_empty(0));
    }
}
