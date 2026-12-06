use digest_auth::{AuthContext, HttpMethod};

/// Gera o valor do cabeçalho `Authorization` a partir do desafio `WWW-Authenticate`.
pub(crate) fn authorization(
    www_authenticate: &str,
    user: &str,
    password: &str,
    uri: &str,
) -> Result<String, digest_auth::Error> {
    let mut prompt = digest_auth::parse(www_authenticate)?;
    let ctx =
        AuthContext::new_with_method(user, password, uri, Option::<&[u8]>::None, HttpMethod::GET);
    Ok(prompt.respond(&ctx)?.to_header_string())
}
