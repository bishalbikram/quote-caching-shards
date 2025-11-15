pub struct NatsPublisher {
    jetstream: jetstream::Context,
}

impl NatsPublisher {
    pub fn new(jetstream: jetstream::Context) -> Self {
        Self { jetstream }
    }
}
