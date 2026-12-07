use std::path::Path;

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [data, model, output] = args.as_slice() else {
        eprintln!("Usage: map-predidx DATA_DIR MODEL NEW_STAGE_FILE");
        std::process::exit(2);
    };
    let result = core::predidx::build_image(Path::new(data), Path::new(model))
        .and_then(|image| core::lexbin::write_atomic(Path::new(output), &image));
    if let Err(error) = result {
        eprintln!("Cannot build predidx-core.sjpi: {error}");
        std::process::exit(1);
    }
}
