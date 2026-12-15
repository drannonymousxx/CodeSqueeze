use crate::{Error, Launch};

pub fn verify(launch: &Launch) -> Result<(), Error> {
    cs_adapter_api::probe::verify(
        &launch.executable,
        &launch.root,
        "contextsqueeze-codex-adapter",
        crate::TOOLS,
    )
    .map_err(|_| Error::Mcp)
}
