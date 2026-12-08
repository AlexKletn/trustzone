pub(crate) trait Listener {
    type Request;
    type Reply;
    type Error;

    fn handle(&self, request: Self::Request) -> Result<Self::Reply, Self::Error>;
}
