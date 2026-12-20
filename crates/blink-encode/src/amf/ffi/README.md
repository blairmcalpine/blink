# AMF bindings

`mod.rs` declares only the AMD Advanced Media Framework (AMF) C ABI types,
vtable layouts, GUIDs, and H.264 encoder property constants that blink uses.
No build-time generation, libclang, or vendored AMD code or binaries;
`amfrt64.dll` loads from the installed AMD driver at runtime.

## Source

- Repository: <https://github.com/GPUOpen-LibrariesAndSDKs/AMF>
- Tag: `v1.5.3`, commit `57ee0cfb0e1a08d9041f77435653794c1b012be0`
- Headers transcribed:
  - `amf/public/include/core/Platform.h`
  - `amf/public/include/core/Result.h`
  - `amf/public/include/core/Version.h`
  - `amf/public/include/core/Interface.h`
  - `amf/public/include/core/Variant.h`
  - `amf/public/include/core/PropertyStorage.h`
  - `amf/public/include/core/Data.h`
  - `amf/public/include/core/Buffer.h`
  - `amf/public/include/core/Surface.h`
  - `amf/public/include/core/Context.h`
  - `amf/public/include/core/Factory.h`
  - `amf/public/include/components/Component.h`
  - `amf/public/include/components/ColorSpace.h`
  - `amf/public/include/components/VideoEncoderVCE.h`
- Runtime minimum version: AMF `1.4.24` (Adrenalin drivers with H.264 VCE/VCN
  support; blink calls `AMFQueryVersion` before `AMFInit`).

## License

The AMF headers are published under the MIT license:

```text
Copyright (c) 2017-2024 Advanced Micro Devices, Inc. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## Layout notes

- `AMFComponentVtbl` follows the `_WIN32` MSVC overloaded-method order
  documented in `components/Component.h` (`GetPropertyInfo` before
  `GetPropertyInfoAt`).
- Every vtable slot is represented explicitly up to the last method used so
  calling indices match the C headers verbatim.
- `AMFVariantStruct` size (24 bytes) and field offsets are asserted at compile
  time.
