#![allow(dead_code)]

mod direct {
    use std::time::{Duration, Instant};

    fn timeout(_: Instant) -> Duration {
        Duration::from_secs(1)
    }

    #[cfg(probe)]
    fn repeated(_: std::time::Duration) -> Duration {
        std::time::Duration::from_secs(1)
    }
}

mod domain {
    pub struct Duration;

    use std::time;

    fn wait(_: Duration, _: time::Duration) {}
}

mod reversed {
    use super::domain;
    use std::time::Duration;

    fn wait(_: Duration, _: domain::Duration) {}
}

mod collision {
    mod time {}
    struct Duration;

    fn wait(_: Duration, _: std::time::Duration) {}

    mod nested {
        use std::time::Duration as StdDuration;

        fn wait(_: super::Duration, _: StdDuration) {}

        fn generic<Duration>(_: Duration, _: StdDuration) {}
    }
}

mod configured {
    #[cfg(test)]
    use super::domain::Duration;
    #[cfg(not(test))]
    use std::time::Duration;

    macro_rules! identity {
        ($ty:ty) => {
            fn identity(value: $ty) -> Duration {
                value
            }
        };
    }
    identity!(Duration);
}

#[cfg(probe)]
mod missing_import {
    fn timeout(_: std::time::Duration) -> std::time::Duration {
        std::time::Duration::from_secs(1)
    }
}

#[cfg(probe)]
mod parent_only {
    use std::time;

    fn timeout(_: time::Duration) {}
}
