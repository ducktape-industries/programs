//! The line that adds a computer, as the container app of a NAS takes it: a Compose file. A NAS lends no terminal
//! whose programs outlive a login, but each keeps the containers of its app running.

/// The Compose file whose container runs `line`. From its second start on the halo that line left there comes first,
/// so that the computer comes back where nothing answers at the address the line downloads from. That halo ends once
/// the network took the computer off its list, and then a new line in the same file brings it in again, over the same
/// volume.
///
/// No service manager answers in a container, so `halo join` keeps the halo there itself. The container has the NAS's
/// own network, which the other computers reach it on and which names it, and of its disk the one volume. It runs as
/// root, which owns that volume, with no more power over the NAS than any program of its users.
///
/// The image is Docker's official Debian with curl, which the line needs and plain Debian lacks. It is pinned to the
/// index of all its platforms, since what its tag names changes and runs as root over the halo's key. The halo comes
/// by the line and never from the image, so a pin stays good while its certificates know the address the line
/// downloads from. Whoever moves it tries the file first.
pub fn in_a_container(line: &str) -> String {
    let line = line.replace('$', "$$");
    format!(
        "\
services:
  ducktape:
    image: buildpack-deps:trixie-curl@sha256:0ef1f7985094f84de459839374fcab108f9d03dd4b324b68bdc6daf7a7905f4c
    network_mode: host
    restart: unless-stopped
    cap_drop: [ALL]
    security_opt: [\"no-new-privileges:true\"]
    environment:
      HOME: /ducktape
    volumes:
      - ducktape:/ducktape
    command:
      - sh
      - -c
      - |
        test -x ~/.local/bin/halo && ~/.local/bin/halo join; {line}
volumes:
  ducktape:
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_has_the_file_as_it_is_made() {
        let guide = include_str!("../../README.md");
        assert!(guide.contains(&in_a_container("<the line>")));
    }

    #[test]
    fn a_dollar_in_the_line_reaches_the_shell() {
        assert!(in_a_container("echo $HOME").contains("; echo $$HOME\n"));
    }
}
