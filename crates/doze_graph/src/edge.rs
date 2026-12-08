/// A directed connection from one node handle to another.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Edge<H> {
    /// Source node handle.
    pub from: H,
    /// Destination node handle.
    pub to: H,
}
