#ifndef RUNNER_DESKTOP_WINDOW_CHANNEL_H_
#define RUNNER_DESKTOP_WINDOW_CHANNEL_H_

#include <windows.h>
#include <shellapi.h>

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>

#include <memory>
#include <optional>
#include <string>

class Win32Window;

// Bridges Flutter MethodChannel("com.seaow.music/desktop_window") to Win32
// window controls, close interception, native Shell_NotifyIconW system tray,
// and raw HWND export for Windows SMTC integration.
class DesktopWindowChannel {
 public:
  DesktopWindowChannel(Win32Window* window,
                       flutter::BinaryMessenger* messenger);
  ~DesktopWindowChannel();

  DesktopWindowChannel(const DesktopWindowChannel&) = delete;
  DesktopWindowChannel& operator=(const DesktopWindowChannel&) = delete;

  // Unregisters the MethodChannel handler and removes any active tray icon.
  // Must be invoked before tearing down FlutterViewController.
  void Shutdown();

  // Handles WM_CLOSE, tray callback messages, and TaskbarCreated BEFORE
  // Flutter's WindowsLifecycleManager sees them.
  std::optional<LRESULT> HandlePreFlutterMessage(HWND hwnd,
                                                 UINT message,
                                                 WPARAM wparam,
                                                 LPARAM lparam);

  // Emits onMaximizeChanged when WM_SIZE transitions maximized state.
  void OnWindowSize(HWND hwnd, WPARAM wparam);

 private:
  void HandleMethodCall(
      const flutter::MethodCall<flutter::EncodableValue>& call,
      std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result);

  void InvokeNoArgs(const char* method_name);
  void SyncMaximizeState();
  bool EnableTrayIcon(const std::string& open_label,
                      const std::string& quit_label);
  void RemoveTrayIcon();
  void ShowTrayContextMenu(HWND hwnd);

  Win32Window* window_ = nullptr;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> channel_;

  bool allow_close_ = false;
  bool has_reported_maximize_ = false;
  bool last_maximized_ = false;

  UINT taskbar_created_msg_ = 0;
  NOTIFYICONDATAW tray_nid_{};
  HICON tray_icon_ = nullptr;
  bool owns_tray_icon_ = false;
  bool tray_active_ = false;
  std::wstring tray_open_label_;
  std::wstring tray_quit_label_;
};

#endif  // RUNNER_DESKTOP_WINDOW_CHANNEL_H_
