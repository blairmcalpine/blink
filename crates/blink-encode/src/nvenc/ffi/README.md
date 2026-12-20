# NVENC bindings

`mod.rs` declares only the NVENC calls blink uses. No build-time generation,
libclang, or vendored NVIDIA code or binaries; `nvEncodeAPI64.dll` loads from
the installed driver at runtime.

## Source

- File: `include/ffnvcodec/nvEncodeAPI.h`
- Repository: <https://github.com/FFmpeg/nv-codec-headers>
- Tag: `n12.1.14.0`, commit `1889e62e2d35ff7aa9baca2bceb14f053785e6f1`
  (the file is byte-identical in `n12.1.14.1`)
- API version: `NVENCAPI_MAJOR_VERSION 12`, `NVENCAPI_MINOR_VERSION 1`
  (Video Codec SDK 12.1)
- Minimum driver (from that repository's README): 531.61 on Windows,
  530.41.03 on Linux

API 12.1 covers all required features and drivers from April 2023 onward.
blink refuses to start if the driver's reported maximum API is below 12.1.

## License

The header carries this header-only MIT notice, not the Video Codec SDK license:

```text
Copyright (c) 2010-2023 NVIDIA Corporation

Permission is hereby granted, free of charge, to any person
obtaining a copy of this software and associated documentation
files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use,
copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the software, and to permit persons to whom the
software is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES
OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT
HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
OTHER DEALINGS IN THE SOFTWARE.
```

## How the layouts were checked

`mod.rs` transcribes full structs, including reserved fields, and asserts sizes
and used field offsets at compile time. Expected values come from:

```sh
clang --target=x86_64-pc-windows-msvc -fsyntax-only \
  -Xclang -fdump-record-layouts-complete layouts.c
```

`layouts.c` includes the header, stubs `windows.h` in two lines (`GUID` and
`RECT`), and declares a variable per struct. Host `offsetof`/`sizeof` agree;
unit tests compare `NV_ENC_*_VER` values printed by that build. `mod.rs` documents
simplifications that preserve size and alignment.

For an API bump, re-transcribe from the matching `nv-codec-headers` tag, rerun
the dump, and update assertions. Minor releases can change layouts and struct
versions (e.g. 12.2); updating version constants alone is insufficient.
