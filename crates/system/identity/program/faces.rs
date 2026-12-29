//! The faces the program brings a network to lend, as its section holds them: a face a folder of
//! `assets/faces`, by name, each its avatar and then its picture for each look.
use std::fs;
use std::path::Path;

/// The looks, each at the byte the contract writes it as.
const LOOKS: [&str; 6] = ["asleep", "working", "working-on", "asking", "glad", "stuck"];

type Face = (Vec<u8>, Vec<(u8, Vec<u8>)>);

pub fn packed(folder: &Path) -> Vec<u8> {
    let listed = fs::read_dir(folder).expect("a folder of faces");
    let mut faces: Vec<_> = listed.map(|face| face.expect("a face").path()).collect();
    faces.sort();
    let faces: Vec<Face> = faces.iter().map(|face| read(face)).collect();
    borsh::to_vec(&faces).expect("faces encode")
}

fn read(face: &Path) -> Face {
    let picture = |named: &str| {
        let file = face.join(format!("{named}.webp"));
        fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
    };
    let looks = (0..).zip(LOOKS).map(|(look, named)| (look, picture(named)));
    (picture("avatar"), looks.collect())
}
