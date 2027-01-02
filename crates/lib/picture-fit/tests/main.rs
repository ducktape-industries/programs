//! That a PNG of the size people send is read within the limits a network is founded with: one read is built from
//! `examples/one-read.rs` with what a program ships with, and run as a chain runs it.
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use abi::kernel::validators::Limits;
use png::{BitDepth, ColorType, Encoder, Filter};
use wasmtime::{Config, Engine, Instance, Module, Store, StoreLimits, StoreLimitsBuilder};

const FUEL_HARNESS_BURNS_TO_READ_A_BYTE_OF_A_FILE: u64 = 10;
const ROWS_TILL_THE_SCREEN_REPEATS: u32 = 240;

static ONE_READ: LazyLock<(Engine, Module)> = LazyLock::new(|| {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("one-read");
    let built = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["build", "--locked", "--release", "--example", "one-read"])
        .args(["--features", "examples"])
        .args(["--target", "wasm32-unknown-unknown"])
        .args(["--config", "profile.release.opt-level=3"])
        .args(["--config", "profile.release.codegen-units=1"])
        .args(["--config", "profile.release.lto=true"])
        .env("CARGO_TARGET_DIR", &target)
        .env("RUSTC", Path::new(env!("CARGO")).with_file_name("rustc"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{said}");
    let mut config = Config::new();
    config.consume_fuel(true);
    config.cranelift_nan_canonicalization(true);
    let engine = Engine::new(&config).unwrap();
    let module = target.join("wasm32-unknown-unknown/release/examples/one_read.wasm");
    let module = Module::from_file(&engine, module).unwrap();
    (engine, module)
});

fn fuel_to_read_within_the_limits(file: &[u8]) -> u64 {
    let (engine, module) = &*ONE_READ;
    let limits = Limits::default();
    let memory = StoreLimitsBuilder::new().memory_size(limits.memory_bytes as usize);
    let mut store: Store<StoreLimits> = Store::new(engine, memory.build());
    store.limiter(|limits| limits);
    store.set_fuel(limits.fuel).unwrap();
    let instance = Instance::new(&mut store, module, &[]).unwrap();
    let room = instance
        .get_typed_func::<u32, u32>(&mut store, "room")
        .unwrap();
    let at = room.call(&mut store, file.len() as u32).unwrap();
    let memory = instance.get_memory(&mut store, "memory").unwrap();
    memory.write(&mut store, at as usize, file).unwrap();
    let read = instance
        .get_typed_func::<(), u32>(&mut store, "longest_side_of_the_copy")
        .unwrap();
    assert_eq!(read.call(&mut store, ()).unwrap(), 1568);
    limits.fuel - store.get_fuel().unwrap()
}

fn screen_of_words_with_a_photograph(
    (width, height): (u32, u32),
    (kind, bits): (ColorType, BitDepth),
    filter: Filter,
    width_of_photograph: u32,
) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = Encoder::new(&mut file, width, height);
    encoder.set_color(kind);
    encoder.set_depth(bits);
    encoder.set_filter(filter);
    let mut dice = 1u32;
    let mut rows = Vec::new();
    for y in 0..ROWS_TILL_THE_SCREEN_REPEATS {
        for x in 0..width {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (dice >> 27) as u8;
            let is_word = y % 40 < 22 && x % 400 < 250 && (x / 5 * 7 + y / 40) % 5 < 2;
            let is_photograph = x >= width - width_of_photograph;
            let pixel = match (is_photograph, is_word) {
                (true, _) => [(x / 16) as u8, (y / 12) as u8, ((x + y) / 24) as u8]
                    .map(|colour| colour.wrapping_add(noise)),
                (false, true) => [40 + noise * 4; 3],
                (false, false) => [250, 250, 247],
            };
            for sample in pixel.iter().chain(&[255]).take(kind.samples()) {
                rows.extend(std::iter::repeat_n(*sample, bits as usize / 8));
            }
        }
    }
    let size = rows.len() / ROWS_TILL_THE_SCREEN_REPEATS as usize * height as usize;
    let rows: Vec<u8> = rows.iter().copied().cycle().take(size).collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rows).unwrap();
    writer.finish().unwrap();
    file
}

fn assert_is_read_within_the_limits(file: &[u8]) {
    let size = file.len() as u64;
    assert!((3_000_000..10_000_000).contains(&size), "{size} bytes");
    let to_open = size * FUEL_HARNESS_BURNS_TO_READ_A_BYTE_OF_A_FILE;
    let burnt = to_open + fuel_to_read_within_the_limits(file);
    println!("{size} bytes burn {} million", burnt / 1_000_000);
    assert!(burnt < Limits::default().fuel);
}

#[test]
fn a_whole_screen_of_a_5k_mac_is_read_within_the_limits() {
    let eight_with_alpha = (ColorType::Rgba, BitDepth::Eight);
    let as_a_mac_writes_it = Filter::Sub;
    assert_is_read_within_the_limits(&screen_of_words_with_a_photograph(
        (5120, 2880),
        eight_with_alpha,
        as_a_mac_writes_it,
        640,
    ));
}

#[test]
fn a_whole_screen_of_a_phone_in_sixteen_bits_is_read_within_the_limits() {
    let sixteen = (ColorType::Rgb, BitDepth::Sixteen);
    let as_a_phone_writes_it = Filter::Adaptive;
    assert_is_read_within_the_limits(&screen_of_words_with_a_photograph(
        (1320, 2868),
        sixteen,
        as_a_phone_writes_it,
        720,
    ));
}
