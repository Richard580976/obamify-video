[(try it here)](https://obamify.com/)
# obamify
revolutionary new technology that turns any image into obama

![example](example.gif)

# How to use

**Use the ui at the top of the window to control the animation, choose between saved transformations, and generate new ones.** You can change the source image and target image, and choose how they are cropped to a square (tip: if both the images are faces, try making the eyes overlap). You can also change these advanced settings:
| Setting               | Description                                                                                     |
|-----------------------|-------------------------------------------------------------------------------------------------|
| resolution            | How many cells the images will be divided into. Higher resolution will capture more high frequency details. |
| proximity importance  | How much the algorithm changes the original image to make it look like the target image. Increase this if you want a more subtle transformation. |
| algorithm             | The algorithm used to calculate the assignment of each pixel. Optimal will find the mathematically optimal solution, but is extremely slow for high resolutions. |

### Video processing (desktop app)
This section of the readme was **AI GENERATED.** The AI can probably explain how to use it way easier than me lol 

Choose **obamify video**, select an MP4, MOV, MKV, WebM, or AVI, then choose an output file. The video settings let you configure:

| Setting | Description |
|---------|-------------|
| Output resolution | Square output at 128×128, 256×256, 384×384, or 512×512. The default is 256×256. |
| Swaps per pixel per generation | Candidate swaps attempted for each pixel in every search generation, from 1 to 128. The default is 16. More swaps give the fast search more chances to improve the match, but increase processing time roughly in proportion to this value. |
| Proximity importance | Controls how strongly the transformation favors the original image, as described above. |
| Target video (Untested) | Optional. Choose another MP4, MOV, MKV, WebM, or AVI to use one target frame per source frame. Frames are matched by frame index; if the target ends first, its last frame remains the target. |

### How The Video Feature Works
Video uses the fast algorithm with a limit of 160 generations. The swaps setting is an attempt budget, not a count of successful swaps; at most `swaps × 160` attempts are made per pixel per frame. At the defaults (16 swaps and 256×256), that is up to about 168 million attempts per frame. Increasing resolution also increases work with the number of pixels, so 512×512 requires four times the frame work of 256×256 at the same swap setting. This bounded search may not converge as fully as the still-image search; increase swaps for a closer match, or lower swaps/resolution for faster processing. Actual time varies by computer and video length.

The processing window shows the number of frames completed and an estimated time remaining when the video reports a usable frame count. The estimate is approximate and can change as processing speed varies. The output is an MP4. Source audio is preserved when present. Processing video requires the `ffmpreg` and `ffprobe` executables to be available on your `PATH`. 

note to self: this "fast algorithm" seems a bit inefficient, surely theres a better algorithm, right? will need to look into this possibly but i am a big idiot so i probably wont be able to find anything

# Installations
**NOTE: Currently there are NO releases. The releases link links to the original Spu7Nix version. If you want to run this version, you are going to need to build this from source.** 
Install the latest version in [releases](https://github.com/Spu7Nix/obamify/releases). Unzip and run the .exe file inside!
**Note for macOS users:**
Run 'xattr -C <path/to/app.app>' in your terminal to remove the damaged app warning. 
### Building from source

1. Install [Rust](https://www.rust-lang.org/tools/install)
2. Run `cargo run --release` in the project folder

#### Running the web version locally
**VIDEO NOT SUPPORTED ON WEB VERSION**
1. Install [Rust](https://www.rust-lang.org/tools/install)
2. Install the required target with `rustup target add wasm32-unknown-unknown`
3. Install Trunk with `cargo install --locked trunk`
4. Run `trunk serve --release --open`

# Contributing

Please open an issue or a pull request if you have any suggestions or find any bugs :)

# How it works

magic
