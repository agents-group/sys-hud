param(
  [int]$ParentPid = 0,
  [int]$IntervalMs = 1500,
  [switch]$ForceWmi
)

$ErrorActionPreference = 'Continue'

$cs = @'
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;

namespace HwSampler
{
    public class Sampler
    {
        [DllImport("pdh.dll", CharSet = CharSet.Unicode, EntryPoint = "PdhOpenQueryW")]
        private static extern uint PdhOpenQuery(string src, IntPtr userData, out IntPtr query);

        [DllImport("pdh.dll", CharSet = CharSet.Unicode, EntryPoint = "PdhAddEnglishCounterW")]
        private static extern uint PdhAddEnglishCounter(IntPtr query, string path, IntPtr userData, out IntPtr counter);

        [DllImport("pdh.dll")]
        private static extern uint PdhCollectQueryData(IntPtr query);

        [DllImport("pdh.dll", CharSet = CharSet.Unicode)]
        private static extern uint PdhGetFormattedCounterArray(IntPtr counter, uint fmt, ref uint bufferSize, out uint itemCount, IntPtr buffer);

        [DllImport("kernel32.dll")]
        private static extern bool GlobalMemoryStatusEx(ref MEMORYSTATUSEX lpBuffer);

        [StructLayout(LayoutKind.Sequential)]
        private struct MEMORYSTATUSEX
        {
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

        [StructLayout(LayoutKind.Explicit)]
        private struct FmtVal
        {
            [FieldOffset(0)] public uint status;
            [FieldOffset(8)] public double value;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct FmtItem
        {
            public IntPtr name;
            public FmtVal val;
        }

        private const uint PDH_FMT_DOUBLE = 0x200;
        private const uint PDH_MORE_DATA = 0x800007D2;

        private readonly IntPtr query;
        private readonly IntPtr cCpuAll;
        private readonly IntPtr cMemAvail;
        private readonly IntPtr cProcId;
        private readonly IntPtr cProcCpu;
        private readonly IntPtr cProcMem;
        private readonly IntPtr cProcIo;
        private readonly IntPtr cProcIoRead;
        private readonly IntPtr cProcIoWrite;
        private readonly IntPtr cGpuEngine;
        private readonly IntPtr cDiskTime;
        private readonly IntPtr cDiskRead;
        private readonly IntPtr cDiskWrite;
        private readonly IntPtr cDiskQueue;
        private readonly int cores = Environment.ProcessorCount;

        private class AppAgg
        {
            public string Name;
            public double Cpu;
            public double Mem;
            public double Gpu;
            public double Io;
            public double IoRead;
            public double IoWrite;
            public int Pid;
            public double BestMem;
            public double Score;
        }

        public Sampler()
        {
            IntPtr q;
            uint r = PdhOpenQuery(null, IntPtr.Zero, out q);
            if (r != 0) throw new Exception("PdhOpenQuery 0x" + r.ToString("X8"));
            query = q;

            AddCounter(@"\Processor(*)\% Processor Time", out cCpuAll);
            AddCounter(@"\Memory\Available MBytes", out cMemAvail);
            AddCounter(@"\Process(*)\ID Process", out cProcId);
            AddCounter(@"\Process(*)\% Processor Time", out cProcCpu);
            AddCounter(@"\Process(*)\Working Set - Private", out cProcMem);
            AddCounter(@"\Process(*)\IO Data Bytes/sec", out cProcIo);
            AddCounter(@"\Process(*)\IO Read Bytes/sec", out cProcIoRead);
            AddCounter(@"\Process(*)\IO Write Bytes/sec", out cProcIoWrite);
            AddCounter(@"\GPU Engine(*)\Utilization Percentage", out cGpuEngine);
            TryAddCounter(@"\LogicalDisk(*)\% Disk Time", out cDiskTime);
            TryAddCounter(@"\LogicalDisk(*)\Disk Read Bytes/sec", out cDiskRead);
            TryAddCounter(@"\LogicalDisk(*)\Disk Write Bytes/sec", out cDiskWrite);
            TryAddCounter(@"\LogicalDisk(*)\Avg. Disk Queue Length", out cDiskQueue);

            PdhCollectQueryData(query);
            System.Threading.Thread.Sleep(150);
            PdhCollectQueryData(query);
        }

        private void AddCounter(string path, out IntPtr handle)
        {
            IntPtr h;
            uint r = PdhAddEnglishCounter(query, path, IntPtr.Zero, out h);
            if (r != 0) throw new Exception("PdhAddEnglishCounter " + path + " 0x" + r.ToString("X8"));
            handle = h;
        }

        private void TryAddCounter(string path, out IntPtr handle)
        {
            handle = IntPtr.Zero;
            IntPtr h;
            uint r = PdhAddEnglishCounter(query, path, IntPtr.Zero, out h);
            if (r == 0) handle = h;
        }

        private struct Pair
        {
            public string Name;
            public double Value;
        }

        private static List<Pair> ReadPairs(IntPtr counter)
        {
            var list = new List<Pair>();
            uint size = 0;
            uint count = 0;
            uint r = PdhGetFormattedCounterArray(counter, PDH_FMT_DOUBLE, ref size, out count, IntPtr.Zero);
            if (r != PDH_MORE_DATA || size == 0) return list;

            IntPtr buffer = Marshal.AllocHGlobal((int)size);
            try
            {
                r = PdhGetFormattedCounterArray(counter, PDH_FMT_DOUBLE, ref size, out count, buffer);
                if (r != 0) return list;
                int itemSize = Marshal.SizeOf(typeof(FmtItem));
                for (int i = 0; i < count; i++)
                {
                    IntPtr p = new IntPtr(buffer.ToInt64() + (long)i * itemSize);
                    FmtItem item = (FmtItem)Marshal.PtrToStructure(p, typeof(FmtItem));
                    string name = Marshal.PtrToStringUni(item.name);
                    if (string.IsNullOrEmpty(name)) continue;
                    Pair pair;
                    pair.Name = name;
                    pair.Value = item.val.value;
                    list.Add(pair);
                }
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
            return list;
        }

        private static void ReadDiskValues(IntPtr counter, Dictionary<string, double> target)
        {
            if (counter == IntPtr.Zero) return;
            foreach (Pair p in ReadPairs(counter))
            {
                string key = p.Name.Trim();
                if (key.Length == 0) continue;
                double value = p.Value;
                if (value < 0) value = 0;
                target[key] = value;
            }
        }

        private static string BaseName(string instance)
        {
            int idx = instance.IndexOf('#');
            return idx > 0 ? instance.Substring(0, idx) : instance;
        }

        private static int ParsePid(string gpuInstance)
        {
            if (gpuInstance == null || !gpuInstance.StartsWith("pid_", StringComparison.Ordinal)) return 0;
            int start = 4;
            int end = gpuInstance.IndexOf('_', start);
            if (end <= start) return 0;
            int pid;
            return int.TryParse(gpuInstance.Substring(start, end - start), out pid) ? pid : 0;
        }

        private static string EngineKey(string gpuInstance)
        {
            int luid = gpuInstance.IndexOf("luid_", StringComparison.Ordinal);
            int eng = gpuInstance.IndexOf("engtype_", StringComparison.Ordinal);
            if (luid < 0) return gpuInstance;
            return gpuInstance.Substring(luid, gpuInstance.Length - luid);
        }

        public Hashtable Sample()
        {
            var sw = Stopwatch.StartNew();
            var timing = new Hashtable();

            PdhCollectQueryData(query);
            timing["collect"] = sw.ElapsedMilliseconds;
            sw.Restart();

            List<Pair> cpuAll = ReadPairs(cCpuAll);
            double cpu = 0;
            foreach (Pair kv in cpuAll)
            {
                if (string.Equals(kv.Name, "_Total", StringComparison.OrdinalIgnoreCase))
                {
                    cpu = kv.Value;
                    break;
                }
            }
            if (cpu < 0) cpu = 0;
            if (cpu > 100) cpu = 100;

            var coreValues = new List<KeyValuePair<int, double>>();
            foreach (Pair kv in cpuAll)
            {
                int coreIndex;
                if (int.TryParse(kv.Name, out coreIndex)) coreValues.Add(new KeyValuePair<int, double>(coreIndex, kv.Value));
            }
            coreValues.Sort(delegate (KeyValuePair<int, double> a, KeyValuePair<int, double> b) { return a.Key.CompareTo(b.Key); });
            var perCore = new ArrayList();
            foreach (KeyValuePair<int, double> kv in coreValues)
            {
                double corePct = kv.Value;
                if (corePct < 0) corePct = 0;
                if (corePct > 100) corePct = 100;
                perCore.Add(Math.Round(corePct, 1));
            }
            timing["cpu"] = sw.ElapsedMilliseconds;
            sw.Restart();

            MEMORYSTATUSEX mem = new MEMORYSTATUSEX();
            mem.dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX));
            ulong totalPhys = 0;
            ulong availPhys = 0;
            if (GlobalMemoryStatusEx(ref mem))
            {
                totalPhys = mem.ullTotalPhys;
                availPhys = mem.ullAvailPhys;
            }
            else
            {
                double availMb = 0;
                List<Pair> avail = ReadPairs(cMemAvail);
                if (avail.Count > 0) availMb = avail[0].Value;
                availPhys = (ulong)(availMb * 1024 * 1024);
            }
            ulong usedPhys = totalPhys >= availPhys ? totalPhys - availPhys : 0;
            timing["mem"] = sw.ElapsedMilliseconds;
            sw.Restart();

            List<Pair> ids = ReadPairs(cProcId);
            timing["ids"] = sw.ElapsedMilliseconds;
            sw.Restart();
            List<Pair> cpus = ReadPairs(cProcCpu);
            timing["procCpu"] = sw.ElapsedMilliseconds;
            sw.Restart();
            List<Pair> mems = ReadPairs(cProcMem);
            timing["procMem"] = sw.ElapsedMilliseconds;
            sw.Restart();
            List<Pair> ios = ReadPairs(cProcIo);
            timing["procIo"] = sw.ElapsedMilliseconds;
            sw.Restart();
            List<Pair> ioReads = ReadPairs(cProcIoRead);
            timing["procIoRead"] = sw.ElapsedMilliseconds;
            sw.Restart();
            List<Pair> ioWrites = ReadPairs(cProcIoWrite);
            timing["procIoWrite"] = sw.ElapsedMilliseconds;
            sw.Restart();
            List<Pair> gpus = ReadPairs(cGpuEngine);
            timing["gpuEngine"] = sw.ElapsedMilliseconds;
            sw.Restart();

            var apps = new Dictionary<string, AppAgg>(StringComparer.OrdinalIgnoreCase);
            var pidToName = new Dictionary<int, string>();

            int n = ids.Count;
            if (cpus.Count < n) n = cpus.Count;
            if (mems.Count < n) n = mems.Count;
            if (ios.Count < n) n = ios.Count;
            if (ioReads.Count < n) n = ioReads.Count;
            if (ioWrites.Count < n) n = ioWrites.Count;
            for (int i = 0; i < n; i++)
            {
                string inst = ids[i].Name;
                string baseName = BaseName(inst);
                if (baseName.Length == 0) continue;
                if (string.Equals(baseName, "_Total", StringComparison.OrdinalIgnoreCase)) continue;
                if (string.Equals(baseName, "Idle", StringComparison.OrdinalIgnoreCase)) continue;

                int pid = (int)ids[i].Value;
                double procCpu = cpus[i].Value / cores;
                if (procCpu < 0) procCpu = 0;

                double procMem = mems[i].Value;
                if (procMem < 0) procMem = 0;

                double procIo = ios[i].Value;
                if (procIo < 0) procIo = 0;

                double procIoRead = ioReads[i].Value;
                if (procIoRead < 0) procIoRead = 0;

                double procIoWrite = ioWrites[i].Value;
                if (procIoWrite < 0) procIoWrite = 0;

                AppAgg agg;
                if (!apps.TryGetValue(baseName, out agg))
                {
                    agg = new AppAgg();
                    agg.Name = baseName;
                    apps[baseName] = agg;
                }
                agg.Cpu += procCpu;
                agg.Mem += procMem;
                agg.Io += procIo;
                agg.IoRead += procIoRead;
                agg.IoWrite += procIoWrite;
                if (procMem >= agg.BestMem)
                {
                    agg.BestMem = procMem;
                    agg.Pid = pid;
                }
                if (pid > 0) pidToName[pid] = baseName;
            }

            var pidGpu = new Dictionary<int, double>();
            var engineTotals = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            foreach (Pair kv in gpus)
            {
                if (kv.Value <= 0) continue;
                int pid = ParsePid(kv.Name);
                double cur;
                if (pid > 0)
                {
                    pidGpu.TryGetValue(pid, out cur);
                    pidGpu[pid] = cur + kv.Value;
                }
                string eng = EngineKey(kv.Name);
                engineTotals.TryGetValue(eng, out cur);
                engineTotals[eng] = cur + kv.Value;
            }

            foreach (KeyValuePair<int, double> kv in pidGpu)
            {
                string baseName;
                if (!pidToName.TryGetValue(kv.Key, out baseName)) continue;
                AppAgg agg;
                if (!apps.TryGetValue(baseName, out agg)) continue;
                double v = kv.Value;
                if (v > 100) v = 100;
                agg.Gpu += v;
            }

            double gpuFallback = 0;
            foreach (KeyValuePair<string, double> kv in engineTotals)
            {
                if (kv.Value > gpuFallback) gpuFallback = kv.Value;
            }
            if (gpuFallback > 100) gpuFallback = 100;

            var diskLoad = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            if (cDiskTime != IntPtr.Zero)
            {
                foreach (Pair p in ReadPairs(cDiskTime))
                {
                    string key = p.Name.Trim();
                    if (key.Length == 0) continue;
                    double value = p.Value;
                    if (value < 0) value = 0;
                    if (value > 100) value = 100;
                    double prev;
                    if (diskLoad.TryGetValue(key, out prev) && prev > value) continue;
                    diskLoad[key] = value;
                }
            }
            var diskRead = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            var diskWrite = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            var diskQueue = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            ReadDiskValues(cDiskRead, diskRead);
            ReadDiskValues(cDiskWrite, diskWrite);
            ReadDiskValues(cDiskQueue, diskQueue);

            var disks = new List<Hashtable>();
            try
            {
                foreach (DriveInfo drive in DriveInfo.GetDrives())
                {
                    DriveType type = drive.DriveType;
                    if (type != DriveType.Fixed && type != DriveType.Removable) continue;
                    if (!drive.IsReady) continue;
                    long total = drive.TotalSize;
                    if (total <= 0) continue;
                    string letter = drive.Name.TrimEnd('\\');
                    double load = 0;
                    double value;
                    if (diskLoad.TryGetValue(letter, out value)) load = value;
                    double read = 0;
                    double write = 0;
                    double queue = 0;
                    if (diskRead.TryGetValue(letter, out value)) read = value;
                    if (diskWrite.TryGetValue(letter, out value)) write = value;
                    if (diskQueue.TryGetValue(letter, out value)) queue = value;
                    Hashtable item = new Hashtable();
                    item["name"] = letter;
                    item["total"] = (double)total;
                    item["free"] = (double)drive.AvailableFreeSpace;
                    item["load"] = Math.Round(load, 1);
                    item["read"] = Math.Round(read, 0);
                    item["write"] = Math.Round(write, 0);
                    item["queue"] = Math.Round(queue, 2);
                    disks.Add(item);
                }
                disks.Sort(delegate (Hashtable a, Hashtable b)
                {
                    return string.Compare((string)a["name"], (string)b["name"], StringComparison.OrdinalIgnoreCase);
                });
            }
            catch
            {
            }

            var list = new List<AppAgg>(apps.Values);
            foreach (AppAgg a in list)
            {
                if (a.Cpu > 100) a.Cpu = 100;
                if (a.Gpu > 100) a.Gpu = 100;
                a.Score = a.Cpu + a.Gpu + (a.Mem / 1073741824.0) * 2.0;
            }
            list.Sort(delegate (AppAgg x, AppAgg y) { return y.Score.CompareTo(x.Score); });

            var arr = new ArrayList();
            int limit = list.Count < 40 ? list.Count : 40;
            for (int i = 0; i < limit; i++)
            {
                AppAgg a = list[i];
                if (a.Score < 0.05 && a.Mem < 50 * 1024 * 1024) continue;
                Hashtable h = new Hashtable();
                h["name"] = a.Name;
                h["cpu"] = Math.Round(a.Cpu, 1);
                h["mem"] = (double)a.Mem;
                h["gpu"] = Math.Round(a.Gpu, 1);
                h["io"] = (double)a.Io;
                h["ioRead"] = (double)a.IoRead;
                h["ioWrite"] = (double)a.IoWrite;
                h["pid"] = a.Pid;
                arr.Add(h);
            }
            timing["agg"] = sw.ElapsedMilliseconds;

            Hashtable result = new Hashtable();
            result["t"] = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            result["cpu"] = Math.Round(cpu, 1);
            result["cores"] = cores;
            result["perCore"] = perCore;
            result["memTotal"] = (double)totalPhys;
            result["memUsed"] = (double)usedPhys;
            result["gpuFallback"] = Math.Round(gpuFallback, 1);
            result["disks"] = disks;
            result["apps"] = arr;
            result["ms"] = timing;
            return result;
        }
    }
}
'@

$native = $true
$sampler = $null
$compileError = ''
if ($ForceWmi) {
  $native = $false
  $compileError = 'forced by -ForceWmi'
} else {
  try {
    Add-Type -TypeDefinition $cs -Language CSharp -ErrorAction Stop
    $sampler = New-Object HwSampler.Sampler
  } catch {
    $native = $false
    $compileError = $_.Exception.Message -replace '["\r\n]', ' '
  }
}

function Get-MemHardware {
  try {
    $modules = @(Get-CimInstance -ClassName Win32_PhysicalMemory -ErrorAction Stop)
    if ($modules.Count -eq 0) { return $null }
    $speed = 0
    $type = 0
    foreach ($m in $modules) {
      $s = [int]$m.ConfiguredClockSpeed
      if ($s -le 0) { $s = [int]$m.Speed }
      if ($s -gt $speed) { $speed = $s }
      $t = [int]$m.SMBIOSMemoryType
      if ($t -gt $type) { $type = $t }
    }
    return [ordered]@{
      count = $modules.Count
      speed = $speed
      type = $type
    }
  } catch {
    return $null
  }
}

$memHw = Get-MemHardware

function Get-WmiSample {
  $cores = [Environment]::ProcessorCount
  $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
  $totalKb = [double]$os.TotalVisibleMemorySize
  $freeKb = [double]$os.FreePhysicalMemory

  $cpu = 0.0
  $perCore = New-Object System.Collections.ArrayList
  $coreData = @{}
  $osPerf = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfOS_Processor -ErrorAction SilentlyContinue
  foreach ($p in $osPerf) {
    $pName = [string]$p.Name
    $value = [double]$p.PercentProcessorTime
    if ($value -lt 0) { $value = 0 }
    if ($value -gt 100) { $value = 100 }
    if ($pName -eq '_Total') {
      $cpu = $value
    } elseif ($pName -match '^\d+$') {
      $coreData[[int]$pName] = $value
    }
  }
  foreach ($k in ($coreData.Keys | Sort-Object)) {
    [void]$perCore.Add([Math]::Round([double]$coreData[$k], 1))
  }

  $agg = @{}
  $pidToName = @{}
  $perf = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -ErrorAction SilentlyContinue
  foreach ($p in $perf) {
    $name = [string]$p.Name
    if ([string]::IsNullOrWhiteSpace($name)) { continue }
    if ($name -eq '_Total' -or $name -eq 'Idle') { continue }
    $idx = $name.IndexOf('#')
    if ($idx -gt 0) { $name = $name.Substring(0, $idx) }
    $procCpu = [double]$p.PercentProcessorTime / $cores
    if ($procCpu -lt 0) { $procCpu = 0 }
    $procMem = [double]$p.WorkingSetPrivate
    if ($procMem -lt 0) { $procMem = 0 }
    $procIo = [double]$p.IODataBytesPersec
    if ($procIo -lt 0) { $procIo = 0 }
    $procIoRead = [double]$p.IOReadBytesPersec
    if ($procIoRead -lt 0) { $procIoRead = 0 }
    $procIoWrite = [double]$p.IOWriteBytesPersec
    if ($procIoWrite -lt 0) { $procIoWrite = 0 }
    $entry = $agg[$name]
    if ($null -eq $entry) {
      $entry = @{ name = $name; cpu = 0.0; mem = 0.0; gpu = 0.0; io = 0.0; ioRead = 0.0; ioWrite = 0.0; pid = 0; best = 0.0 }
    }
    $entry.cpu = [double]$entry.cpu + $procCpu
    $entry.mem = [double]$entry.mem + $procMem
    $entry.io = [double]$entry.io + $procIo
    $entry.ioRead = [double]$entry.ioRead + $procIoRead
    $entry.ioWrite = [double]$entry.ioWrite + $procIoWrite
    if ($procMem -ge [double]$entry.best) {
      $entry.best = $procMem
      $entry.pid = [int]$p.IDProcess
    }
    if ([int]$p.IDProcess -gt 0) { $pidToName[[int]$p.IDProcess] = $name }
    $agg[$name] = $entry
  }

  $pidGpu = @{}
  $engineTotals = @{}
  $gpuPerf = Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction SilentlyContinue
  foreach ($g in $gpuPerf) {
    $util = [double]$g.UtilizationPercentage
    if ($util -le 0) { continue }
    $gpuName = [string]$g.Name
    if ($gpuName -match '^pid_(\d+)_') {
      $procId = [int]$Matches[1]
      if ($pidGpu.ContainsKey($procId)) { $pidGpu[$procId] = $pidGpu[$procId] + $util }
      else { $pidGpu[$procId] = $util }
    }
    $key = $gpuName
    $luid = $key.IndexOf('luid_')
    if ($luid -ge 0) { $key = $key.Substring($luid) }
    if ($engineTotals.ContainsKey($key)) { $engineTotals[$key] = $engineTotals[$key] + $util }
    else { $engineTotals[$key] = $util }
  }
  foreach ($kv in $pidGpu.GetEnumerator()) {
    $procName = $pidToName[$kv.Key]
    if (-not $procName) { continue }
    if ($agg.ContainsKey($procName)) {
      $agg[$procName].gpu = [double]$agg[$procName].gpu + [double]$kv.Value
    }
  }

  $gpuTotal = 0.0
  foreach ($value in $engineTotals.Values) {
    if ([double]$value -gt $gpuTotal) { $gpuTotal = [double]$value }
  }
  if ($gpuTotal -gt 100) { $gpuTotal = 100 }

  $disks = New-Object System.Collections.ArrayList
  $diskLoad = @{}
  $diskStats = @{}
  try {
    $dl = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfDisk_LogicalDisk -ErrorAction SilentlyContinue
    foreach ($d in $dl) {
      $n = [string]$d.Name
      if ([string]::IsNullOrWhiteSpace($n)) { continue }
      $v = [double]$d.PercentDiskTime
      if ($v -lt 0) { $v = 0 }
      if ($v -gt 100) { $v = 100 }
      if (-not $diskLoad.ContainsKey($n) -or $v -gt [double]$diskLoad[$n]) { $diskLoad[$n] = $v }
      $read = [double]$d.DiskReadBytesPersec
      if ($read -lt 0) { $read = 0 }
      $write = [double]$d.DiskWriteBytesPersec
      if ($write -lt 0) { $write = 0 }
      $queue = [double]$d.AvgDiskQueueLength
      if ($queue -lt 0 -or $queue -gt 1000) { $queue = 0 }
      $diskStats[$n] = @{ read = $read; write = $write; queue = $queue }
    }
    $ld = Get-CimInstance -ClassName Win32_LogicalDisk -Filter 'DriveType=3' -ErrorAction SilentlyContinue
    foreach ($d in $ld) {
      $name = [string]$d.DeviceID
      $total = [double]$d.Size
      if ($total -le 0) { continue }
      $load = 0.0
      if ($diskLoad.ContainsKey($name)) { $load = [double]$diskLoad[$name] }
      $read = 0.0
      $write = 0.0
      $queue = 0.0
      if ($diskStats.ContainsKey($name)) {
        $read = [double]$diskStats[$name].read
        $write = [double]$diskStats[$name].write
        $queue = [double]$diskStats[$name].queue
      }
      [void]$disks.Add([ordered]@{
        name = $name
        total = $total
        free = [double]$d.FreeSpace
        load = [Math]::Round($load, 1)
        read = [Math]::Round($read, 0)
        write = [Math]::Round($write, 0)
        queue = [Math]::Round($queue, 2)
      })
    }
  } catch { }

  $list = New-Object System.Collections.ArrayList
  foreach ($entry in $agg.Values) {
    if ($entry.cpu -gt 100) { $entry.cpu = 100 }
    if ($entry.gpu -gt 100) { $entry.gpu = 100 }
    if ($entry.mem -lt 0) { $entry.mem = 0 }
    $score = [double]$entry.cpu + [double]$entry.gpu + ([double]$entry.mem / 1073741824.0) * 2.0
    if ($score -lt 0.05 -and $entry.mem -lt 52428800) { continue }
    [void]$list.Add([pscustomobject]@{
      name = $entry.name
      cpu = [Math]::Round([double]$entry.cpu, 1)
      mem = [double]$entry.mem
      gpu = [Math]::Round([double]$entry.gpu, 1)
      io = [double]$entry.io
      ioRead = [double]$entry.ioRead
      ioWrite = [double]$entry.ioWrite
      pid = [int]$entry.pid
      score = $score
    })
  }
  $sorted = $list | Sort-Object -Property score -Descending
  $apps = New-Object System.Collections.ArrayList
  foreach ($item in $sorted) {
    if ($apps.Count -ge 40) { break }
    [void]$apps.Add([ordered]@{
      name = $item.name
      cpu = $item.cpu
      mem = $item.mem
      gpu = $item.gpu
      io = $item.io
      ioRead = $item.ioRead
      ioWrite = $item.ioWrite
      pid = $item.pid
    })
  }

  return [ordered]@{
    t = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    cpu = [Math]::Round($cpu, 1)
    cores = $cores
    perCore = $perCore
    memTotal = $totalKb * 1024
    memUsed = ($totalKb - $freeKb) * 1024
    gpuFallback = [Math]::Round($gpuTotal, 1)
    disks = $disks
    apps = $apps
    mode = 'wmi'
  }
}

while ($true) {
  if ($ParentPid -gt 0) {
    $parent = Get-Process -Id $ParentPid -ErrorAction SilentlyContinue
    if (-not $parent) { break }
  }
  try {
    if ($native) {
      $payload = $sampler.Sample()
      $payload['mode'] = 'pdh'
    } else {
      $payload = Get-WmiSample
    }
    if ($null -ne $memHw) { $payload['memHw'] = $memHw }
    $json = $payload | ConvertTo-Json -Depth 6 -Compress
    [Console]::Out.WriteLine($json)
    [Console]::Out.Flush()
  } catch {
    $msg = $_.Exception.Message -replace '["\r\n]', ' '
    [Console]::Out.WriteLine('{"error":"sample: ' + $msg + '"}')
    [Console]::Out.Flush()
  }
  Start-Sleep -Milliseconds $IntervalMs
}
