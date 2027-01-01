use heron_tex::{compile_s3, S3Project};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = S3Project::from_uri("s3://papers/attention/")?.with_r2_account("accountid");
    let doc = compile_s3(&project, "main.tex").await?;
    println!("{}", doc.title);
    Ok(())
}
