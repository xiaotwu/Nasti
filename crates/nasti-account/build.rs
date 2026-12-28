fn main() {
    // The publisher's sign-in client is compiled into `src/oauth.rs` (decision D9).
    println!("cargo:rerun-if-env-changed=NASTI_APP_YOUTUBE_CLIENT_ID");
    println!("cargo:rerun-if-env-changed=NASTI_APP_YOUTUBE_CLIENT_SECRET");
}
