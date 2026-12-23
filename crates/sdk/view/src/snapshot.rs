//! State transfer into a fresh root entity without replaying construction.
//! The bytes are the view's own serde as the wire's named MessagePack.
use crate::{App, Driver, View, wire};
impl<V: View> Driver<V> {
    pub fn snapshot(&self) -> Result<Vec<u8>, String> {
        self.entity.read(|view| wire::try_encode(view))
    }
    pub(crate) fn from_snapshot_dressed(
        app: App,
        bytes: &[u8],
        dress: fn(&mut V),
    ) -> Result<Self, String> {
        let view = wire::decode(bytes)?;
        Ok(Self::dressed_in(app, Some(view), dress))
    }
}
