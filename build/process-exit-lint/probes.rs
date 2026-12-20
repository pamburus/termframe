#![deny(clippy::disallowed_methods)]

#[cfg(probe)]
pub mod library {
    use std::process::exit as terminate;

    mod facade {
        pub(super) use std::process::exit as stop;
    }

    pub fn qualified() -> ! {
        std::process::exit(1)
    }

    pub fn aliased() -> ! {
        terminate(1)
    }

    pub fn reexported() -> ! {
        facade::stop(1)
    }
}

pub mod local {
    fn exit(_: i32) {}

    pub fn finish() {
        exit(1);
    }
}

#[expect(clippy::disallowed_methods, reason = "the binary owns the exit status")]
fn main() {
    std::process::exit(1);
}
