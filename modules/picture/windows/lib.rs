use super::api::{Context, DiscardPictureArgs, Operations};

#[derive(Default)]
pub struct Provider;

impl Operations for Provider {
    fn discard_picture(&mut self, context: &Context, _: DiscardPictureArgs) -> Result<bool, String> {
        match std::fs::remove_file(context.app_data_dir()?.join("picture.png")) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.to_string()),
        }
    }
}
