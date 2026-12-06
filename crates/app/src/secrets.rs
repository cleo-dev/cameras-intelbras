//! Senha do gravador no Gerenciador de Credenciais do Windows (RNF08).

const SERVICE: &str = "Cameras";

fn account(user: &str, host: &str) -> String {
    format!("{user}@{host}")
}

pub fn get_password(user: &str, host: &str) -> Option<String> {
    let entry = keyring::Entry::new(SERVICE, &account(user, host)).ok()?;
    match entry.get_password() {
        Ok(p) => Some(p),
        Err(keyring::Error::NoEntry) => None,
        Err(e) => {
            tracing::warn!("cofre de credenciais: {e}");
            None
        }
    }
}

pub fn set_password(user: &str, host: &str, password: &str) -> anyhow::Result<()> {
    keyring::Entry::new(SERVICE, &account(user, host))?.set_password(password)?;
    Ok(())
}

pub fn delete_password(user: &str, host: &str) {
    if let Ok(e) = keyring::Entry::new(SERVICE, &account(user, host)) {
        let _ = e.delete_credential();
    }
}
