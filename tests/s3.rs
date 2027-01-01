use heron_tex::S3Project;

#[test]
fn parses_s3_and_r2_project_uris() {
    let project = S3Project::from_uri("s3://papers/attention/").expect("uri");
    assert_eq!(project.bucket, "papers");
    assert_eq!(project.prefix, "attention/");
    let project = S3Project::from_uri("s3://heron-blobs")
        .expect("bucket")
        .with_endpoint("https://example.r2.cloudflarestorage.com")
        .with_region("auto");
    assert_eq!(project.bucket, "heron-blobs");
    assert!(project.prefix.is_empty());
    assert_eq!(project.region.as_deref(), Some("auto"));
}

#[test]
fn rejects_non_s3_uris() {
    assert!(S3Project::from_uri("https://example.com/papers").is_err());
    assert!(S3Project::from_uri("s3://").is_err());
}
