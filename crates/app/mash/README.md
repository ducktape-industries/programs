# mash

`ducktape-industries/mash` sets a photograph in small print. A files path and a few words go in. Out comes the same picture made of those words: its darks are bare ground, and its lights are filled with print, faint where the photograph is dim and dense where it is bright. With no words it answers the photograph itself, toned to the same ground and ink, so that the two stand side by side.

It prints a picture somebody has and draws none: harness's `image_generate` draws a photograph, and its path goes in here.

## Ops

- `Print { picture, words, exposure }`, any account: prints the file at `picture` and keeps the print in files at `/shared/mash/<16 hex digits of its sha256>.png` (`.jpeg` without words), as mash's own account. It returns the path, the snapshot, the length, the sides and the content type, which are what a message's attachment takes. The name is the picture's own bytes, so the same print asked twice is the same file. It is refused where the path names no file, the file is no png, jpeg, webp or gif, a word is blank or holds a letter the typeface has not (the refusal names it), or files takes no write there.

## Queries

- `Sheet { picture, words, exposure }`, anyone: the bytes `Print` would keep, with nothing written.

## How a picture comes about

A block never draws. `Print` asks mash's own `Sheet` with `Ctx::query_outside`, which one validator answers outside the block, puts the answer's bytes and has files commit them. So a print costs the network one ordinary commit, whatever the photograph's size. No other validator draws it again: that the picture is what `Sheet` answers is that validator's word, and anyone sees it for themselves by asking `Sheet` again.

`Sheet` goes through these files in order:

1. `picture.rs` reads the file, turns it the way its camera says is up, and lays its light on a grid. The answer keeps the photograph's shape, its longer side 1600 points, and a cell of the grid is two points each way.
2. `kinds.rs` gives each cell one of five kinds: ground, faint, middle, deep or bare ink. Grain is evened out where nothing happens, what is beside a thing sets it off, and a speck goes with its neighbours. A deep part keeps a rim of bare ink, and one too narrow for letters is bare all through, so a thing keeps its outline.
3. `print.rs` fills one sheet with the words for each of the three lettered kinds, and each cell shows what it covers of its kind's sheet. The words are picked by a row of numbers that is the same on every computer, so the same photograph and words make the same picture.
4. `picture.rs` writes it: a png of 16 shades from the ground to the ink, 30 to 70 KB, or a jpeg where there are no words.

`exposure` is how much of the light is taken, in hundredths, 100 where none is named. A photograph whose subject is dim loses it in print, and 130 to 240 brings it back without drawing the photograph again.

The typeface is Pretendard, whole, from `crates/sdk/design`: Latin, Hangul and kana.

mash keeps no table. While files takes a print's bytes mash holds them on its `drawn/` lines and lets go once files has them. Where files refuses the commit they stay held until the next print takes their place.
