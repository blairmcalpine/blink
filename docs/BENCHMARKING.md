# Benchmarking

Target: NVIDIA ShadowPlay parity (a few percent FPS loss or less). PRs touching
capture, color conversion, encode, the packet ring, muxing, thread priorities,
or per-frame allocations must include before/after results from this procedure.

## What you need

- Windows on the NVIDIA or AMD GPU and driver under test.
- Recent [PresentMon](https://github.com/GameTechDev/PresentMon) CLI or CapFrameX.
- Separate 3D and video encode utilization measurements (`nvidia-smi` on NVIDIA, Task Manager or HWiNFO on AMD).
- Exact hardware and software versions; use the [environment template](#environment).

## Reference workload: CS2

Use fullscreen Counter-Strike 2 (CS2): its CPU load and frame pacing expose regressions.

1. Use a benchmark map or demo with identical inputs and camera motion; no free-roaming.
2. Warm up for one minute for shader compilation and stable clocks.
3. Test native panel mode and stretched fullscreen 4:3 (e.g. 1280x960, GPU
   full-panel scaling) to exercise `stretch_to` and mode changes.
4. In each mode, test **blink off** and **blink recording** (buffering, not
   saving). Optionally test **clip save in progress** to check the low-priority remux.
5. Run each configuration and state three times; report the median.

## PresentMon capture

Start PresentMon before the sequence and capture the full run. Use the same
duration each time. Run each command on one line in `cmd` or PowerShell:

```bat
PresentMon --process_name cs2.exe --output_file native-off.csv --terminate_after_seconds 120
PresentMon --process_name cs2.exe --output_file native-blinking.csv --terminate_after_seconds 120
```

Repeat in stretched 4:3 as `stretched-off.csv` and `stretched-blinking.csv`.
If flags differ, check `PresentMon --help` for process and duration flags.
With CapFrameX, use the same sequence, configurations, and export metrics.

## GPU engine attribution

Sample GPU engines during each run:

```bat
nvidia-smi --query-gpu=utilization.gpu,utilization.encoder,utilization.decoder --format=csv --loop-ms=500
```

Compare 3D and encoder utilization with blink off vs. recording. Measure
blink's share of total CPU via Task Manager, `typeperf`, or process CPU time.

## What to report

Fill in FPS, frame times, CPU, and average GPU engine utilization below for
each configuration and state. Give signed deltas from baseline (e.g. average
FPS −1.8%, 1% low −2.4%), raw CSVs or links, run count, and whether values are medians.

## Results template

Copy the results table into the PR twice, once for each display configuration,
and include the environment table.

### Native resolution (`WIDTHxHEIGHT @ REFRESH`)

| Metric | blink off | blink recording | Delta |
| --- | --- | --- | --- |
| Average FPS | | | |
| 1% low FPS | | | |
| Frame time p50 (ms) | | | |
| Frame time p95 (ms) | | | |
| Frame time p99 (ms) | | | |
| Max frame time (ms) | | | |
| blink CPU usage (% total) | n/a | | n/a |
| GPU 3D engine utilization (%) | | | |
| GPU video encode utilization (%) | | | |

### Stretched 4:3 (`1280x960` scaled to panel)

Repeat the native results table for this mode.

### Environment

| Field | Value |
| --- | --- |
| CPU | |
| GPU | |
| GPU driver version | |
| Windows version and build | |
| Display mode and refresh rate | |
| GPU scaling mode | |
| Game build | |
| blink commit | |
| PresentMon or CapFrameX version | |
| Runs per state | |

## Interpreting results

- Identical runs can vary by a few percent. If deltas are within noise, run
  longer or repeat more before claiming a win.
- Prioritize 1% lows and p99 frame time over small changes in average FPS.
- Encoder use should rise while 3D stays near baseline. If 3D rises, check
  for work that belongs on the hardware encoder (NVENC/AMF) or the CPU.
- If per-frame CPU rises, check hot-path allocation first, then blocking and copies.

Run on hardware; hosted CI has no NVIDIA or AMD GPU.
