use plait_client::host::{Client, Error, decode};
use serde::{Serialize, de::DeserializeOwned};

pub struct HostFrame<T> {
    pub result: Result<T, Error>,
    pub line: Vec<u8>,
}

/// A request opens one stream. Keep complete lines for verbatim JSON output.
pub trait Wire {
    fn lines(
        &self,
        request: &impl Serialize,
    ) -> Result<impl FnMut() -> Result<Vec<u8>, Error>, Error>;

    fn read_reply<T: DeserializeOwned>(
        &self,
        request: &impl Serialize,
    ) -> Result<HostFrame<T>, Error> {
        let mut lines = self.lines(request)?;
        let line = lines()?;
        Ok(HostFrame {
            result: decode(&line),
            line,
        })
    }
}

impl Wire for Client {
    fn lines(
        &self,
        request: &impl Serialize,
    ) -> Result<impl FnMut() -> Result<Vec<u8>, Error>, Error> {
        self.read_lines(request)
    }
}
