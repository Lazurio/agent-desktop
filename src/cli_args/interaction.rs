use clap::Args;

#[derive(Args, Debug, Default)]
pub(crate) struct InteractionArgs {
    #[arg(
        long,
        global = true,
        help = "Prefer physical delivery for natural input commands and permit focus/cursor side effects. Default is strict headless semantic delivery."
    )]
    pub headed: bool,
    #[arg(
        long = "require-target-for-coordinates",
        global = true,
        help = "Refuse pointer input at screen coordinates unless the command names its target app with --app"
    )]
    pub require_target_for_coordinates: bool,
}
