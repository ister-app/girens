//! The tokens of accounts and servers, which the application keeps in the
//! keyring of the platform. A token is looked up by its `uuid`.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

type Answer<T> = Pin<Box<dyn Future<Output = Result<T, String>>>>;

/// The keyring of the platform. Used from the main thread.
pub trait Keyring {
    /// The token stored for an account or server uuid.
    fn lookup(&self, uuid: &str) -> Answer<Option<String>>;
    /// Stores `token` under `label`. `attributes` includes `uuid`.
    fn store(
        &self,
        label: &'static str,
        attributes: Vec<(&'static str, String)>,
        token: String,
    ) -> Answer<()>;
    fn clear(&self, uuid: &str) -> Answer<()>;
}

thread_local! {
    static KEYRING: RefCell<Option<Rc<dyn Keyring>>> = const { RefCell::new(None) };
}

/// Hands in the keyring, on the main thread.
pub fn set_keyring(keyring: Rc<dyn Keyring>) {
    KEYRING.set(Some(keyring));
}

#[cfg(not(test))]
fn keyring() -> Result<Rc<dyn Keyring>, String> {
    KEYRING
        .with_borrow(Clone::clone)
        .ok_or_else(|| "the application has no keyring".to_owned())
}

#[cfg(test)]
thread_local! {
    /// Stands in for the keyring under test: tokens by their `uuid`.
    pub static TEST_KEYRING: RefCell<std::collections::HashMap<String, String>> =
        RefCell::default();
}

/// The token stored for an account or server uuid.
pub async fn lookup(uuid: &str) -> Result<Option<String>, String> {
    #[cfg(test)]
    return Ok(TEST_KEYRING.with_borrow(|keyring| keyring.get(uuid).cloned()));
    #[cfg(not(test))]
    keyring()?.lookup(uuid).await
}

/// Stores `token` under `label`. `attributes` must include `uuid`.
pub async fn store(
    label: &'static str,
    attributes: Vec<(&'static str, String)>,
    token: String,
) -> Result<(), String> {
    #[cfg(test)]
    {
        let uuid = attributes.iter().find(|(name, _)| *name == "uuid");
        let uuid = uuid.expect("a token is stored by its uuid").1.clone();
        TEST_KEYRING.with_borrow_mut(|keyring| keyring.insert(uuid, token));
        let _ = label;
        Ok(())
    }
    #[cfg(not(test))]
    keyring()?.store(label, attributes, token).await
}

pub async fn clear(uuid: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        TEST_KEYRING.with_borrow_mut(|keyring| keyring.remove(uuid));
        Ok(())
    }
    #[cfg(not(test))]
    keyring()?.clear(uuid).await
}
