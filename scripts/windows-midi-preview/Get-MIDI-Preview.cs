// Optional OpenTheremin Bridge Windows MIDI preview downloader. MIT, see LICENSE.
// Build with scripts/windows-midi-preview/build.ps1 or the x64 .NET Framework compiler.
// %windir%\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /platform:x64 /optimize+ /r:System.IO.Compression.dll /r:System.Management.dll /r:System.Net.Http.dll Get-MIDI-Preview.cs
using System;
using System.IO;
using System.IO.Compression;
using System.Management;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Threading;

static class Preview {
    // Match the host's API contract in scripts/build-windows-midi.ps1.
    const string Package = "Windows.Devices.Midi2.0.99.107-preview.15.nupkg";
    const string Url = "https://github.com/microsoft/MIDI/releases/download/inbox-preview-15/" + Package;
    const long PackageBytes = 106405704;
    const string Sha = "267A321F3D07AB4C6702684C674CF001F4198A91CC73D5D061DD03F160FF5C3F";
    static readonly string Root = AppDomain.CurrentDomain.BaseDirectory;
    // Install resources before the DLL. An interrupted install can be resumed.
    static readonly string[] Names = {"Windows.Devices.Midi2.pri", "Windows.Devices.Midi2.dll"};
    static readonly string[] Checksums = {
        "D04A030D84C77C6BE8C0F2018A6D70FCD142AB5C940644B74223523F975DA9FA",
        "3FFFEBB5809C2621C27D21ACEA5F778E5A691850189D8750AD5CFBE218A24D94"
    };

    static void Require(bool ok, string message) {
        if (!ok) throw new InvalidOperationException(message);
    }

    static void Verify(Stream input, string expected, string name) {
        using (var sha = SHA256.Create()) {
            string hash = BitConverter.ToString(sha.ComputeHash(input)).Replace("-", "");
            Require(hash == expected, "SHA-256 mismatch for " + name + ". Use a fresh copy.");
        }
    }

    static void Download(string path) {
        ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12;
        using (var deadline = new CancellationTokenSource(TimeSpan.FromMinutes(5)))
        using (var client = new HttpClient()) {
            client.DefaultRequestHeaders.UserAgent.ParseAdd("OpenTheremin-Bridge/Windows-MIDI-Preview");
            // Bound both memory and disk use even if the server omits Content-Length.
            using (var response = client.GetAsync(Url, HttpCompletionOption.ResponseHeadersRead,
                                                  deadline.Token).GetAwaiter().GetResult()) {
                response.EnsureSuccessStatusCode();
                Require(response.RequestMessage.RequestUri.Scheme == "https", "Insecure redirect.");
                long? length = response.Content.Headers.ContentLength;
                Require(!length.HasValue || length == PackageBytes, "Unexpected Microsoft package size.");
                // HeadersRead ends HttpClient's own timeout when headers arrive.
                using (deadline.Token.Register(response.Dispose))
                using (var input = response.Content.ReadAsStreamAsync().GetAwaiter().GetResult())
                using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write)) {
                    byte[] buffer = new byte[65536];
                    int count;
                    while ((count = input.Read(buffer, 0, buffer.Length)) > 0) {
                        deadline.Token.ThrowIfCancellationRequested();
                        Require(output.Length + count <= PackageBytes, "Microsoft package too large.");
                        output.Write(buffer, 0, count);
                    }
                }
            }
        }
    }

    static void Extract(string archivePath, string temp) {
        // Keep the same read handle from verification through extraction.
        using (var input = File.OpenRead(archivePath)) {
            Require(input.Length == PackageBytes, "Unexpected file size. Use " + Package + ".");
            Verify(input, Sha, Package);
            input.Position = 0;
            using (var archive = new ZipArchive(input, ZipArchiveMode.Read)) {
                for (int i = 0; i < Names.Length; i++) {
                    var entry = archive.GetEntry("runtimes/win-x64/native/" + Names[i]);
                    Require(entry != null, "Missing " + Names[i] + " in the package.");
                    string path = Path.Combine(temp, Names[i]);
                    using (var src = entry.Open())
                    using (var dest = new FileStream(path, FileMode.CreateNew, FileAccess.Write)) src.CopyTo(dest);
                    using (var file = File.OpenRead(path)) Verify(file, Checksums[i], Names[i]);
                }
            }
        }
    }

    static bool VerifiedLocalFile(int index) {
        string name = Names[index];
        string path = Path.Combine(Root, name);
        Require(!Directory.Exists(path), "A folder named " + name + " already exists. Use a fresh folder.");
        if (!File.Exists(path)) return false;
        using (var file = File.OpenRead(path)) Verify(file, Checksums[index], name);
        return true;
    }

    static bool NeedsPreview() {
        bool supported = false;
        using (var query = new ManagementObjectSearcher("SELECT ProductType, BuildNumber FROM Win32_OperatingSystem"))
        using (var result = query.Get()) {
            foreach (var os in result)
                supported = Convert.ToInt32(os["ProductType"]) == 1 && Convert.ToInt32(os["BuildNumber"]) >= 26200;
        }
        Require(supported && Environment.GetEnvironmentVariable("PROCESSOR_ARCHITECTURE") == "AMD64",
                "The optional API requires Windows 11 x64 25H2 or later. You can still use an existing MIDI output.");
        foreach (string file in new[] {"opentheremin-bridge.exe", "opentheremin-bridge-gui.exe", "opentheremin-midi-host.exe"})
            Require(File.Exists(Path.Combine(Root, file)), "Missing " + file + ". Extract the entire ZIP into a writable folder.");
        if (File.Exists(Path.Combine(Environment.SystemDirectory, Names[1]))) {
            Console.WriteLine("Windows already provides the MIDI API. No preview download needed.");
            return false;
        }
        foreach (string dep in new[] {"msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"})
            Require(File.Exists(Path.Combine(Environment.SystemDirectory, dep)),
                    "Missing " + dep + ". The Microsoft preview needs the Visual C++ x64 runtime. See https://aka.ms/vc14/vc_redist.x64.exe");
        bool ready = true;
        for (int i = 0; i < Names.Length; i++) ready &= VerifiedLocalFile(i);
        if (ready) Console.WriteLine("Both Microsoft preview files are present and verified in this folder.");
        else Console.WriteLine("Windows.Devices.Midi2 preview files are missing or incomplete.");
        return !ready;
    }

    static int Run(string[] args) {
        Require(args.Length <= 1, "Pass one local package path or use --help.");
        Console.WriteLine("OpenTheremin Bridge | Windows MIDI preview");
        if (args.Length == 1 && args[0] == "--help") {
            Console.WriteLine("Get-MIDI-Preview.exe [--check | local-package.nupkg]");
            Console.WriteLine("Use --check for a read-only file check. Run with no arguments to download after confirmation.");
            Console.WriteLine("For offline setup, drag this Microsoft package onto the helper.");
            Console.WriteLine(Url);
            return 0;
        }
        bool check = args.Length == 1 && args[0] == "--check";
        Console.WriteLine("This checks API files only. Use opentheremin-bridge.exe list to check service availability.");
        if (!NeedsPreview()) return 0;
        if (check) return 2;
        if (args.Length == 1) Require(File.Exists(args[0]), "Cannot find the local Microsoft package.");
        Console.WriteLine("Close Bridge first. This adds two preview files to this folder only.");
        Console.WriteLine("On some Windows builds, closing a virtual port can stall MIDI until a restart.");
        if (args.Length == 0) Console.WriteLine("Download 106 MB from Microsoft at " + Url);
        else Console.WriteLine("Verify the local Microsoft package " + args[0]);
        Console.Write("Type Y and press Enter to continue. ");
        if (!String.Equals(Console.ReadLine(), "y", StringComparison.OrdinalIgnoreCase)) {
            Console.WriteLine("Cancelled.");
            return 0;
        }
        string temp = Path.Combine(Root, Guid.NewGuid().ToString("N"));
        string download = Path.Combine(temp, Package);
        Directory.CreateDirectory(temp);
        try {
            if (args.Length == 0) {
                Console.WriteLine("Downloading and verifying the Microsoft preview...");
                Download(download);
            }
            Extract(args.Length == 0 ? download : args[0], temp);
            // Verify existing files again in case another setup completed while downloading.
            // File.Move never overwrites a destination created between the check and move.
            for (int i = 0; i < Names.Length; i++) {
                if (!VerifiedLocalFile(i)) File.Move(Path.Combine(temp, Names[i]), Path.Combine(Root, Names[i]));
            }
            Console.WriteLine("Verified. Open Bridge and choose Create virtual port.");
        } finally {
            foreach (string name in Names) File.Delete(Path.Combine(temp, name));
            File.Delete(download);
            Directory.Delete(temp, false);
        }
        return 0;
    }

    static int Main(string[] args) {
        try { return Run(args); }
        catch (Exception e) { Console.Error.WriteLine(e.GetBaseException().Message); return 1; }
        finally {
            if (!Console.IsInputRedirected && (args.Length == 0 || !args[0].StartsWith("--", StringComparison.Ordinal))) {
                Console.WriteLine("Press Enter to close.");
                Console.ReadLine();
            }
        }
    }
}
