// Optional Windows MIDI Services host. A private pipe is the lifetime of the
// Bridge worker: EOF also closes the session if the worker crashes.
#define NOMINMAX
#include <windows.h>
#include <winternl.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Devices.Midi2.h>
#include <winrt/Windows.Devices.Midi2.Diagnostics.h>
#include <winrt/Windows.Devices.Midi2.Enumeration.h>
#include <winrt/Windows.Devices.Midi2.Transports.Virtual.h>
#include <array>
#include <cstdint>
#include <cwchar>
#include <iostream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>

namespace midi = winrt::Windows::Devices::Midi2;
namespace info = midi::Enumeration;
namespace virt = midi::Transports::Virtual;

static void require(bool ok, char const* message) {
    if (!ok) throw std::runtime_error(message);
}

// A blocked WinRT call can prevent the pipe reader seeing EOF after a crash.
// Watch a process handle so PID reuse cannot extend the deadline.
static void watch_parent(wchar_t const* text) {
    wchar_t* end = nullptr;
    DWORD pid = std::wcstoul(text, &end, 10);
    require(pid && end && !*end, "Invalid Bridge process ID.");
    winrt::handle parent{OpenProcess(SYNCHRONIZE, FALSE, pid)};
    require(!!parent, "Bridge process unavailable.");
    std::thread([parent = std::move(parent)] {
        WaitForSingleObject(parent.get(), INFINITE);
        Sleep(6000);
        TerminateProcess(GetCurrentProcess(), 1);
    }).detach();
}

static void check_api() {
    RTL_OSVERSIONINFOEXW version{};
    version.dwOSVersionInfoSize = sizeof(version);
    auto get_version = reinterpret_cast<LONG(WINAPI*)(PRTL_OSVERSIONINFOW)>(
        GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "RtlGetVersion"));
    require(get_version && get_version(reinterpret_cast<PRTL_OSVERSIONINFOW>(&version)) == 0 &&
            version.dwMajorVersion >= 10 && version.dwBuildNumber >= 26200 &&
            version.wProductType == VER_NT_WORKSTATION,
            "Windows MIDI Services requires Windows 11 25H2 or later.");
    require(midi::MidiApi::EnsureServiceAvailable(), "Windows MIDI Service is unavailable.");
    require(midi::MidiApi::GetCurrentlySelectedApiMode() == midi::MidiApiMode::FullWindowsMidiServicesMode,
            "Full Windows MIDI Services mode is required for WinMM clients.");
    require(virt::MidiVirtualDeviceManager::IsTransportAvailable(),
            "The Windows virtual MIDI transport is unavailable.");
    // Enumeration can still work when the MIDI data plane is stalled. Use
    // Microsoft's internal diagnostic endpoint before publishing a device.
    auto ping = midi::Diagnostics::MidiDiagnostics::PingService(1, 500);
    require(ping && ping.Success(), "Windows MIDI Service did not answer a diagnostic ping.");
}

static void serve(winrt::hstring const& name) {
    require(!name.empty() && name.size() <= 31 && std::wstring_view(name).find(L'\\') == std::wstring_view::npos,
            "Use a MIDI source name of up to 31 characters without backslashes.");
    winrt::handle instance{CreateMutexW(nullptr, FALSE, (L"Local\\OpenTheremin-" + std::wstring(name)).c_str())};
    require(instance && GetLastError() != ERROR_ALREADY_EXISTS,
            "This MIDI source is already open. Choose a different name.");
    // The service can retain an old device ID during teardown. Give each
    // session a distinct alphanumeric ID, even if Windows reuses a PID.
    GUID guid{};
    winrt::check_hresult(CoCreateGuid(&guid));
    auto id = std::wstring(winrt::to_hstring(winrt::guid{guid}));
    std::erase_if(id, [](wchar_t c) { return c == L'{' || c == L'}' || c == L'-'; });
    info::MidiDeclaredEndpointInfo declared;
    declared.Name(name);
    declared.ProductInstanceId(L"OTB" + id.substr(0, 16));
    declared.SpecificationVersionMajor(1);
    declared.SpecificationVersionMinor(1);
    declared.SupportsMidi10Protocol(true);
    declared.SupportsMidi20Protocol(false);
    declared.HasStaticFunctionBlocks(true);
    declared.DeclaredFunctionBlockCount(1);
    info::MidiFunctionBlock block;
    block.Number(0);
    block.Name(name);
    block.IsActive(true);
    block.Direction(info::MidiFunctionBlockDirection::BlockOutput);
    block.UIHint(info::MidiFunctionBlockUIHint::Sender);
    block.RepresentsMidi10Connection(info::MidiFunctionBlockRepresentsMidi10Connection::YesBandwidthUnrestricted);
    block.FirstGroup(midi::MidiGroup(uint8_t{0}));
    block.GroupCount(1);

    virt::MidiVirtualDeviceCreationConfig config(name, L"OpenTheremin USB serial MIDI", L"OpenTheremin", declared);
    config.CreateOnlyUmpEndpoints(false);
    config.FunctionBlocks().Append(block);
    auto session = midi::MidiSession::Create(L"OpenTheremin Bridge");
    require(!!session, "Could not create a Windows MIDI session.");
    auto device = virt::MidiVirtualDeviceManager::CreateVirtualDevice(config);
    require(!!device, "Could not create a virtual MIDI device.");
    auto connection = session.CreateEndpointConnection(device.DeviceEndpointDeviceId());
    require(!!connection, "Could not connect to the virtual device.");
    require(connection.AddMessageProcessingPlugin(device) == midi::MidiMessageProcessingPluginAddResult::Succeeded,
            "Could not install MIDI endpoint discovery.");
    require(connection.Open(), "Could not open the virtual MIDI source.");
    std::cout << "READY" << std::endl;
    auto input = GetStdHandle(STD_INPUT_HANDLE);
    auto output = GetStdHandle(STD_OUTPUT_HANDLE);
    bool valid = true;
    for (;;) {
        // Fixed little-endian frames. The UMP message type determines the
        // number of words. Acknowledge only after Windows accepts the packet.
        std::array<uint32_t, 2> words{};
        DWORD offset = 0;
        while (offset < sizeof(words)) {
            DWORD read = 0;
            if (!ReadFile(input, reinterpret_cast<char*>(words.data()) + offset,
                          static_cast<DWORD>(sizeof(words)) - offset, &read, nullptr) || !read) break;
            offset += read;
        }
        if (!offset) break;
        if (offset != sizeof(words)) { valid = false; break; }
        const auto type = words[0] >> 28;
        if (type < 1 || type > 3) { valid = false; break; }
        auto result = type == 3 ? connection.SendSingleMessageWords(0, words[0], words[1])
                                : connection.SendSingleMessageWords(0, words[0]);
        char ack = midi::MidiEndpointConnection::SendMessageSucceeded(result) ? '+' : '-';
        DWORD sent = 0;
        if (!WriteFile(output, &ack, 1, &sent, nullptr) || sent != 1 || ack != '+') break;
    }
    connection.RemoveMessageProcessingPlugin(device.PluginId());
    session.DisconnectEndpointConnection(connection.ConnectionId());
    session.Close();
    require(valid, "Malformed MIDI frame.");
}

int wmain(int argc, wchar_t** argv) {
    try {
        if (argc >= 4 && std::wstring_view(argv[argc - 2]) == L"--parent") {
            watch_parent(argv[argc - 1]);
            argc -= 2;
        } else {
            require(argc == 2 && std::wstring_view(argv[1]) == L"--probe", "Start virtual MIDI through Bridge.");
        }
        require(SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32),
                "Could not restrict MIDI API search paths.");
        winrt::init_apartment();
        check_api();
        if (argc == 2 && std::wstring_view(argv[1]) == L"--probe") {
            std::cout << "OK Windows MIDI Services ("
                      << (midi::MidiApi::IsSystemProvided() ? "system" : "app-local preview")
                      << ", full mode)" << std::endl;
        } else if (argc == 3 && std::wstring_view(argv[1]) == L"--serve") {
            serve(argv[2]);
        } else {
            throw std::runtime_error("Expected --probe or --serve NAME.");
        }
        return 0;
    } catch (winrt::hresult_error const& error) {
        if (error.code() == REGDB_E_CLASSNOTREG) {
            std::cout << "ERROR Windows.Devices.Midi2 runtime missing. See Windows MIDI setup." << std::endl;
            return 1;
        }
        std::cout << "ERROR Windows.Devices.Midi2 API unavailable (0x" << std::hex
                  << static_cast<uint32_t>(error.code().value) << ")." << std::endl;
    } catch (std::exception const& error) {
        std::cout << "ERROR " << error.what() << std::endl;
    }
    return 1;
}
