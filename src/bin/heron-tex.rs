#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use heron_tex::{compile_s3, compile_store, FsStore, S3Project};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "heron-tex",
    about = "Compile TeX into a readable draft from disk or S3"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compile a local project directory.
    Compile {
        entrypoint: String,
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Compile a project stored in S3, R2, or another S3-compatible bucket.
    S3 {
        entrypoint: String,
        #[arg(long)]
        bucket: Option<String>,
        #[arg(long, default_value = "")]
        prefix: String,
        #[arg(long)]
        uri: Option<String>,
        #[arg(long, env = "AWS_ENDPOINT_URL")]
        endpoint: Option<String>,
        #[arg(long, env = "R2_ACCOUNT_ID")]
        r2_account: Option<String>,
        #[arg(long)]
        region: Option<String>,
        #[arg(long, env = "AWS_ACCESS_KEY_ID")]
        access_key_id: Option<String>,
        #[arg(long, env = "AWS_SECRET_ACCESS_KEY")]
        secret_access_key: Option<String>,
        #[arg(long)]
        allow_http: bool,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let doc = match cli.command {
        Command::Compile { entrypoint, dir } => compile_store(&FsStore::new(dir), &entrypoint)?,
        Command::S3 {
            entrypoint,
            bucket,
            prefix,
            uri,
            endpoint,
            r2_account,
            region,
            access_key_id,
            secret_access_key,
            allow_http,
        } => {
            let mut project = if let Some(uri) = uri {
                S3Project::from_uri(&uri)?
            } else {
                S3Project::new(
                    bucket.ok_or("pass --bucket or --uri s3://bucket/prefix")?,
                    prefix,
                )
            };
            if let Some(account) = r2_account {
                project = project.with_r2_account(account);
            }
            if endpoint.is_some() {
                project.endpoint = endpoint;
            }
            project.region = region;
            project.access_key_id = access_key_id;
            project.secret_access_key = secret_access_key;
            project.allow_http = allow_http;
            compile_s3(&project, &entrypoint).await?
        }
    };
    println!("{}", serde_json::to_string_pretty(&doc)?);
    Ok(())
}
