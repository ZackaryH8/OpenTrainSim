# oracle

Runs the original game's code to check what was read in IDA. `GameManagerVC64.dll` is loaded into a
small host under Wine, with no game, Steam or window, at IDA's image base. `oracle.py` is an MCP
server around it: allocate, write, read, call and stub by IDA address. A crash reports the faulting
address and the next run starts a fresh process.

Needs `wine`, `cargo-xwin` and the game installed under `~/.local/share/Steam`.

```
cargo xwin build --release --target x86_64-pc-windows-msvc   # in this folder
claude mcp add tsc-oracle -- python3 "$PWD/oracle.py"
```

The Wine prefix is made on first use in `~/.local/share/opentrainsim-oracle`.

## What it can check

Good for code that reads only what it is given: maths, curves, parsing, state machines on one
object, the DLL's own Lua. Only static initialisers have run, so a function that reaches the world,
the renderer or a manager needs those objects built by hand or the calls stubbed. PhysX is a separate
DLL and is not set up. For behaviour of the whole game, use `../hook` and `../drive`.

OpenAL works too, without a sound device: `alGetProcAddress` (pointer at 0x1811fbad0) gives
`alcLoopbackOpenDeviceSOFT` and `alcRenderSamplesSOFT`. Open a loopback device and context, make the import slots of
`alcOpenDevice` (0x1811fbb40) and `alcCreateContext` (0x1811fbb58) return them, stub `setOutputDevice` 0x1807a7820
and `checkSoundCapabilities` 0x1807a7c10, then call the game's `cSoundSystemPcOAl::initialise` 0x1807a6470.
Render one more block before measuring: a source stopped just before fades out over the next one.

A stub overwrites 16 bytes, so do not stub a function shorter than that.

This is not a sandbox: the game code runs as you, and can write files.
