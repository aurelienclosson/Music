#include <windows.h>
#include <shobjidl.h>

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>

#include <algorithm>
#include <cstdlib>
#include <string>
#include <vector>

#include "flutter_window.h"
#include "utils.h"

namespace {

std::wstring ReadEnvString(const wchar_t* name) {
  const DWORD needed = ::GetEnvironmentVariableW(name, nullptr, 0);
  if (needed <= 1) {
    return {};
  }
  std::wstring value(needed - 1, L'\0');
  const DWORD written = ::GetEnvironmentVariableW(name, value.data(), needed);
  if (written == 0 || written >= needed) {
    return {};
  }
  value.resize(written);
  return value;
}

DWORD ReadPrimaryPid(const std::wstring& pid_path) {
  HANDLE file = ::CreateFileW(pid_path.c_str(), GENERIC_READ,
                              FILE_SHARE_READ | FILE_SHARE_WRITE |
                                  FILE_SHARE_DELETE,
                              nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL,
                              nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    return 0;
  }
  char buf[32] = {};
  DWORD bytes_read = 0;
  const BOOL ok = ::ReadFile(file, buf, sizeof(buf) - 1, &bytes_read, nullptr);
  ::CloseHandle(file);
  if (!ok || bytes_read == 0) {
    return 0;
  }
  buf[bytes_read] = '\0';
  const unsigned long parsed = std::strtoul(buf, nullptr, 10);
  return parsed > 0 ? static_cast<DWORD>(parsed) : 0;
}

void WriteWakeupSignal(const std::wstring& local_dir) {
  const DWORD self_pid = ::GetCurrentProcessId();
  const std::string payload = std::to_string(self_pid);
  const std::wstring tmp_path =
      local_dir + L"\\wakeup.signal." + std::to_wstring(self_pid) + L".tmp";
  const std::wstring signal_path = local_dir + L"\\wakeup.signal";
  HANDLE file = ::CreateFileW(tmp_path.c_str(), GENERIC_WRITE, 0, nullptr,
                              CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    return;
  }
  DWORD written = 0;
  const BOOL ok = ::WriteFile(file, payload.data(),
                              static_cast<DWORD>(payload.size()), &written,
                              nullptr);
  ::CloseHandle(file);
  if (ok && written == payload.size()) {
    if (!::MoveFileExW(tmp_path.c_str(), signal_path.c_str(),
                       MOVEFILE_REPLACE_EXISTING)) {
      ::DeleteFileW(tmp_path.c_str());
    }
  } else {
    ::DeleteFileW(tmp_path.c_str());
  }
}

// Fast zero-flash single-instance check before creating the Win32 Flutter
// window. When an existing Seaow Music instance holds `instance.lock` (e.g.
// hidden in the system tray), grant it foreground rights, emit `wakeup.signal`,
// and exit immediately without flashing a second window.
bool TryWakeExistingInstanceAndExit() {
  if (!ReadEnvString(L"SEAOW_UPDATE_RESTART").empty()) {
    return false;
  }
  const std::wstring local_app_data = ReadEnvString(L"LOCALAPPDATA");
  if (local_app_data.empty()) {
    return false;
  }
  const std::wstring local_dir = local_app_data + L"\\Seaow\\Music";
  const std::wstring lock_path = local_dir + L"\\instance.lock";
  HANDLE lock_file = ::CreateFileW(lock_path.c_str(),
                                   GENERIC_READ | GENERIC_WRITE, 0, nullptr,
                                   OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL,
                                   nullptr);
  if (lock_file != INVALID_HANDLE_VALUE) {
    ::CloseHandle(lock_file);
    return false;
  }
  if (::GetLastError() != ERROR_SHARING_VIOLATION) {
    return false;
  }
  const DWORD primary_pid = ReadPrimaryPid(local_dir + L"\\instance.pid");
  ::AllowSetForegroundWindow(primary_pid != 0 ? primary_pid : ASFW_ANY);
  WriteWakeupSignal(local_dir);
  return true;
}

}  // namespace

int APIENTRY wWinMain(_In_ HINSTANCE instance,
                      _In_opt_ HINSTANCE prev,
                      _In_ wchar_t* command_line,
                      _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  // Initialize COM before configuring taskbar identity and Flutter engine.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
  static_cast<void>(
      ::SetCurrentProcessExplicitAppUserModelID(L"com.seaow.music"));

  if (TryWakeExistingInstanceAndExit()) {
    ::CoUninitialize();
    return EXIT_SUCCESS;
  }

  flutter::DartProject project(L"data");

  std::vector<std::string> command_line_arguments = GetCommandLineArguments();
  const bool start_minimized =
      std::find(command_line_arguments.begin(), command_line_arguments.end(),
                "--minimized") != command_line_arguments.end();

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  FlutterWindow window(project, start_minimized);
  Win32Window::Point origin(10, 10);
  Win32Window::Size size(1280, 800);
  if (!window.Create(L"Seaow Music", origin, size)) {
    ::CoUninitialize();
    return EXIT_FAILURE;
  }
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessageW(&msg, nullptr, 0, 0) > 0) {
    ::TranslateMessage(&msg);
    ::DispatchMessageW(&msg);
  }

  ::CoUninitialize();
  return EXIT_SUCCESS;
}
