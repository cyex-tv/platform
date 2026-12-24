//! `sqlx::migrate!` reads the migrations when it compiles, but cargo doesn't know about new files:
//! without this, a cached build (the Docker one keeps target/) leaves a new migration out.

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
