use crate::cli::{api_base, local_http_client, render_sessions_table};
use crate::paths::HerdallPaths;
use crate::protocol::SessionsResponse;
use anyhow::{Context, Result};

pub async fn run_status(
    paths: &HerdallPaths,
    port: u16,
    include_ended: bool,
    json_out: bool,
) -> Result<()> {
    let token = paths
        .read_token()
        .context("could not read auth.token — is herdall daemon running?")?;
    let base = api_base(port);
    let url = format!("{base}/v1/sessions?include_ended={include_ended}");
    let client = local_http_client()?;
    let resp = client
        .get(&url)
        .bearer_auth(&token)
        .send()
        .await
        .with_context(|| format!("failed to reach herdall daemon at {base}"))?
        .error_for_status()?
        .json::<SessionsResponse>()
        .await?;

    if json_out {
        println!("{}", serde_json::to_string_pretty(&resp)?);
    } else {
        print!("{}", render_sessions_table(&resp.sessions));
    }
    Ok(())
}
