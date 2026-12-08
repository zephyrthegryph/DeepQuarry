# Starts Dream Seeker minimized inside a job object (kill-on-close) and ends the whole tree after -Seconds: every process
# Dream Seeker starts joins the job, so none outlives the run (runtime/docs/net-threads.md "Dream Seeker runs"). Nothing
# drives the mouse or keyboard. Prints the pids it saw in the job and any process it could not end.
#   powershell -NoProfile -File runtime/tools/run_seeker_job.ps1 -Url byond://127.0.0.1:17998 -Seconds 240
param([string]$Url, [int]$Seconds = 240, [string]$Seeker = 'D:\Program Files (x86)\BYOND516\bin\dreamseeker.exe')
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class SeekerJob {
  [StructLayout(LayoutKind.Sequential)] public struct BASIC { public long a; public long b; public uint LimitFlags; public UIntPtr c; public UIntPtr d; public uint e; public UIntPtr f; public uint g; public uint h; }
  [StructLayout(LayoutKind.Sequential)] public struct IOC { public ulong a,b,c,d,e,f; }
  [StructLayout(LayoutKind.Sequential)] public struct EXT { public BASIC Basic; public IOC Io; public UIntPtr p1,p2,p3,p4; }
  [StructLayout(LayoutKind.Sequential)] public struct LIST { public uint Assigned; public uint Listed; [MarshalAs(UnmanagedType.ByValArray, SizeConst=256)] public UIntPtr[] Ids; }
  [DllImport("kernel32.dll", SetLastError=true)] public static extern IntPtr CreateJobObject(IntPtr a, string n);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool SetInformationJobObject(IntPtr j, int c, ref EXT i, int l);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool AssignProcessToJobObject(IntPtr j, IntPtr p);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool TerminateJobObject(IntPtr j, uint code);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool QueryInformationJobObject(IntPtr j, int c, ref LIST i, int l, IntPtr r);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool CloseHandle(IntPtr h);
  public static IntPtr Make() {
    IntPtr j = CreateJobObject(IntPtr.Zero, null);
    EXT e = new EXT(); e.Basic.LimitFlags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    if (!SetInformationJobObject(j, 9, ref e, Marshal.SizeOf(typeof(EXT)))) throw new Exception("SetInformationJobObject " + Marshal.GetLastWin32Error());
    return j;
  }
  public static uint[] Pids(IntPtr j) {
    LIST l = new LIST(); l.Ids = new UIntPtr[256];
    QueryInformationJobObject(j, 3, ref l, Marshal.SizeOf(typeof(LIST)), IntPtr.Zero);
    uint[] r = new uint[l.Listed]; for (int i = 0; i < l.Listed; i++) r[i] = (uint)l.Ids[i].ToUInt64(); return r;
  }
}
"@
$job = [SeekerJob]::Make()
$p = Start-Process -FilePath $Seeker -ArgumentList $Url -WindowStyle Minimized -PassThru
if (-not [SeekerJob]::AssignProcessToJobObject($job, $p.Handle)) { Write-Output "assign failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
Write-Output "seeker pid $($p.Id) in the job"
$seen = @{}
for ($t = 0; $t -lt $Seconds; $t++) { foreach ($x in [SeekerJob]::Pids($job)) { $seen[$x] = 1 }; Start-Sleep -Seconds 1 }
Write-Output ("job pids seen: " + (($seen.Keys | Sort-Object) -join ' '))
[void][SeekerJob]::TerminateJobObject($job, 1)
Start-Sleep -Milliseconds 800
foreach ($x in $seen.Keys) { if (Get-Process -Id $x -ErrorAction SilentlyContinue) { Write-Output "could not end pid $x" } }
# A Dream Seeker process outside the job that this seeker started (a parent pid in the seen set) is reported, not fought.
Get-CimInstance Win32_Process -Filter "Name='dreamseeker.exe'" | Where-Object { $seen.ContainsKey([uint32]$_.ParentProcessId) -and -not $seen.ContainsKey([uint32]$_.ProcessId) } | ForEach-Object { Write-Output "outside the job: pid $($_.ProcessId) (parent $($_.ParentProcessId))" }
[void][SeekerJob]::CloseHandle($job)
Write-Output "seeker job closed"
