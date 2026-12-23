// Run from the per-machine driver package. Register exactly one KAudio devnode.
#include <windows.h>
#include <setupapi.h>
#include <newdev.h>
#include <devguid.h>
#include <filesystem>
#include <string>
#pragma comment(lib, "setupapi")
#pragma comment(lib, "newdev")
#pragma comment(lib, "uuid")
namespace fs = std::filesystem;
constexpr wchar_t instance[] = L"ROOT\\KAUDIORENDER\\0000";
constexpr wchar_t hardware[] = L"ROOT\\KAudioRender\0";
struct DeviceList {
    HDEVINFO list = SetupDiCreateDeviceInfoList(&GUID_DEVCLASS_MEDIA, nullptr);
    ~DeviceList() { if (list != INVALID_HANDLE_VALUE) SetupDiDestroyDeviceInfoList(list); }
};
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return ERROR_BAD_ARGUMENTS;
    wchar_t path[MAX_PATH];
    DWORD length = GetModuleFileNameW(nullptr, path, MAX_PATH);
    if (length == 0 || length >= MAX_PATH) return ERROR_BAD_PATHNAME;
    auto inf = fs::path(path).parent_path() / L"KAudioRender.inf";
    DeviceList devices;
    SP_DEVINFO_DATA node{sizeof(node)};
    bool exists = SetupDiOpenDeviceInfoW(devices.list, instance, nullptr, 0, &node) != FALSE;
    DWORD openError = exists ? ERROR_SUCCESS : GetLastError();
    if (!exists && openError != ERROR_NO_SUCH_DEVINST && openError != ERROR_NOT_FOUND) return openError;
    BOOL reboot = FALSE;
    if (std::wstring(argv[1]) == L"remove") {
        if (exists && !DiUninstallDevice(nullptr, devices.list, &node, 0, &reboot)) return GetLastError();
        if (!DiUninstallDriverW(nullptr, inf.c_str(), 0, &reboot)) {
            DWORD e = GetLastError();
            if (e != ERROR_NOT_FOUND && e != ERROR_NO_MORE_ITEMS && e != ERROR_FILE_NOT_FOUND) return e;
        }
        return 0;
    }
    if (std::wstring(argv[1]) != L"install") return ERROR_BAD_ARGUMENTS;
    if (!exists) {
        if (!SetupDiCreateDeviceInfoW(devices.list, instance, &GUID_DEVCLASS_MEDIA, L"KAudio Virtual Output",
                                      nullptr, 0, &node)) return GetLastError();
        if (!SetupDiSetDeviceRegistryPropertyW(devices.list, &node, SPDRP_HARDWAREID,
                reinterpret_cast<const BYTE*>(hardware), sizeof(hardware))) return GetLastError();
        if (!SetupDiCallClassInstaller(DIF_REGISTERDEVICE, devices.list, &node)) return GetLastError();
    }
    if (!UpdateDriverForPlugAndPlayDevicesW(nullptr, hardware, inf.c_str(), INSTALLFLAG_NONINTERACTIVE, &reboot)) {
        DWORD e = GetLastError();
        if (!exists) DiUninstallDevice(nullptr, devices.list, &node, 0, &reboot);
        return e;
    }
    return 0;
}
