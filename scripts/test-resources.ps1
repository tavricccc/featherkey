# Process-wide sampler for a single verification run.
function Start-ResourceSampler([int]$IntervalMs = 1000) {
    try {
        if (-not ('Shanjie.NativePerfSampler' -as [type])) {
            Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
namespace Shanjie {
    public sealed class NativePerfSampler : IDisposable {
        [StructLayout(LayoutKind.Sequential)]
        public struct FILETIME { public uint Low; public uint High; }
        [StructLayout(LayoutKind.Sequential)]
        public struct MEMORYSTATUSEX {
            public uint dwLength;
            public uint dwMemoryLoad;
            public ulong ullTotalPhys;
            public ulong ullAvailPhys;
            public ulong ullTotalPageFile;
            public ulong ullAvailPageFile;
            public ulong ullTotalVirtual;
            public ulong ullAvailVirtual;
            public ulong ullAvailExtendedVirtual;
        }
        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool GetSystemTimes(out FILETIME idle, out FILETIME kernel, out FILETIME user);
        [DllImport("kernel32.dll", SetLastError = true)]
        public static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX stat);
        public static ulong ToUInt64(FILETIME ft) { return ((ulong)ft.High << 32) | ft.Low; }
        public static bool Sample(out ulong idle, out ulong total, out double usedMb, out double usedPct) {
            idle = 0; total = 0; usedMb = 0; usedPct = 0;
            FILETIME i, k, u;
            if (!GetSystemTimes(out i, out k, out u)) return false;
            idle = ToUInt64(i);
            total = ToUInt64(k) + ToUInt64(u);
            var m = new MEMORYSTATUSEX();
            m.dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX));
            if (!GlobalMemoryStatusEx(ref m) || m.ullTotalPhys == 0) return false;
            usedMb = (m.ullTotalPhys - m.ullAvailPhys) / (1024.0 * 1024.0);
            usedPct = (double)(m.ullTotalPhys - m.ullAvailPhys) * 100.0 / (double)m.ullTotalPhys;
            return true;
        }
        private readonly object _gate = new object();
        private Timer _timer;
        private ulong _prevIdle;
        private ulong _prevTotal;
        private double _cpuSum;
        private int _cpuCount;
        private double _cpuPeak;
        private double _ramPeakMb;
        private double _ramPeakPct;
        private bool _stopped;
        private NativePerfSampler(ulong i0, ulong t0, double m0, double p0, int intervalMs) {
            _prevIdle = i0;
            _prevTotal = t0;
            _ramPeakMb = m0;
            _ramPeakPct = p0;
            _timer = new Timer(_ => Record(), null, intervalMs, intervalMs);
        }
        public static NativePerfSampler Start(int intervalMs) {
            if (intervalMs <= 0) intervalMs = 1000;
            ulong i0, t0; double m0, p0;
            if (!Sample(out i0, out t0, out m0, out p0)) return null;
            return new NativePerfSampler(i0, t0, m0, p0, intervalMs);
        }
        private void Record() {
            lock (_gate) {
                if (_stopped) return;
                RecordLocked();
            }
        }
        private void RecordLocked() {
            ulong i1, t1; double m1, p1;
            if (!Sample(out i1, out t1, out m1, out p1)) return;
            if (t1 > _prevTotal) {
                ulong dTotal = t1 - _prevTotal;
                ulong dIdle = i1 >= _prevIdle ? (i1 - _prevIdle) : 0;
                double busy = Math.Clamp((1.0 - ((double)dIdle / (double)dTotal)) * 100.0, 0.0, 100.0);
                _cpuSum += busy;
                _cpuCount++;
                if (busy > _cpuPeak) _cpuPeak = busy;
            }
            _prevIdle = i1;
            _prevTotal = t1;
            if (m1 > _ramPeakMb) _ramPeakMb = m1;
            if (p1 > _ramPeakPct) _ramPeakPct = p1;
        }
        public void StopAndSnapshot(out int cpuCount, out double cpuAvg, out double cpuPeak, out double ramPeakMb, out double ramPeakPct) {
            lock (_gate) {
                if (!_stopped) {
                    _stopped = true;
                    RecordLocked();
                }
                cpuCount = _cpuCount;
                cpuAvg = _cpuCount > 0 ? _cpuSum / _cpuCount : 0.0;
                cpuPeak = _cpuPeak;
                ramPeakMb = _ramPeakMb;
                ramPeakPct = _ramPeakPct;
            }
            Dispose();
        }
        public void Dispose() {
            Timer t;
            lock (_gate) {
                _stopped = true;
                t = _timer;
                _timer = null;
            }
            if (t != null) t.Dispose();
        }
    }
}
'@ -ErrorAction Stop
        }
        return [Shanjie.NativePerfSampler]::Start($IntervalMs)
    } catch {
        return $null
    }
}
function Stop-ResourceSampler($Sampler) {
    if (!$Sampler) {
        return [ordered]@{ cpu_avg_percent = 'unavailable'; cpu_peak_percent = 'unavailable'; ram_peak_used_mb = 'unavailable'; ram_peak_percent = 'unavailable'; sample_count = 0 }
    }
    [int]$cpuCount = 0; [double]$cpuAvg = 0; [double]$cpuPeak = 0; [double]$ramPeakMb = 0; [double]$ramPeakPct = 0
    $Sampler.StopAndSnapshot([ref]$cpuCount, [ref]$cpuAvg, [ref]$cpuPeak, [ref]$ramPeakMb, [ref]$ramPeakPct)
    return [ordered]@{
        cpu_avg_percent = if ($cpuCount -gt 0) { [Math]::Round($cpuAvg, 1) } else { 'unavailable' }
        cpu_peak_percent = if ($cpuCount -gt 0) { [Math]::Round($cpuPeak, 1) } else { 'unavailable' }
        ram_peak_used_mb = [Math]::Round($ramPeakMb, 1)
        ram_peak_percent = [Math]::Round($ramPeakPct, 1)
        sample_count = $cpuCount
    }
}
