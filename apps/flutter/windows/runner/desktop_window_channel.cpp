#include "desktop_window_channel.h"

#include <flutter/standard_method_codec.h>

#include <cstdint>
#include <cwchar>
#include <utility>

#include "resource.h"
#include "utils.h"
#include "win32_window.h"

namespace {

constexpr char kDesktopWindowChannelName[] = "com.seaow.music/desktop_window";
constexpr UINT kTrayIconId = 1u;
constexpr UINT kTrayCallbackMessage = WM_APP + 1;
constexpr UINT kTrayMenuOpenId = 1001u;
constexpr UINT kTrayMenuQuitId = 1002u;
constexpr wchar_t kTrayTooltip[] = L"Seaow Music";

bool ReadBoolArg(const flutter::EncodableMap& map,
                 const char* key,
                 bool fallback) {
  const auto it = map.find(flutter::EncodableValue(key));
  if (it == map.end()) {
    return fallback;
  }
  const auto* val = std::get_if<bool>(&it->second);
  return val != nullptr ? *val : fallback;
}

std::string ReadStringArg(const flutter::EncodableMap& map,
                          const char* key,
                          const char* fallback) {
  const auto it = map.find(flutter::EncodableValue(key));
  if (it == map.end()) {
    return std::string(fallback);
  }
  const auto* val = std::get_if<std::string>(&it->second);
  return (val != nullptr && !val->empty()) ? *val : std::string(fallback);
}

}  // namespace

DesktopWindowChannel::DesktopWindowChannel(Win32Window* window,
                                           flutter::BinaryMessenger* messenger)
    : window_(window),
      taskbar_created_msg_(::RegisterWindowMessageW(L"TaskbarCreated")),
      tray_open_label_(L"Open"),
      tray_quit_label_(L"Quit") {
  if (messenger == nullptr) {
    return;
  }
  channel_ = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      messenger, kDesktopWindowChannelName,
      &flutter::StandardMethodCodec::GetInstance());
  channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                 result) {
        HandleMethodCall(call, std::move(result));
      });
}

DesktopWindowChannel::~DesktopWindowChannel() {
  Shutdown();
}

void DesktopWindowChannel::Shutdown() {
  RemoveTrayIcon();
  if (channel_) {
    channel_->SetMethodCallHandler(nullptr);
    channel_.reset();
  }
}

void DesktopWindowChannel::InvokeNoArgs(const char* method_name) {
  if (!channel_) {
    return;
  }
  channel_->InvokeMethod(method_name, nullptr);
}

void DesktopWindowChannel::SyncMaximizeState() {
  if (window_ == nullptr || !channel_) {
    return;
  }
  const bool is_max = window_->IsWindowMaximized();
  if (!has_reported_maximize_ || is_max != last_maximized_) {
    has_reported_maximize_ = true;
    last_maximized_ = is_max;
    flutter::EncodableMap payload;
    payload[flutter::EncodableValue("maximized")] =
        flutter::EncodableValue(is_max);
    channel_->InvokeMethod(
        "onMaximizeChanged",
        std::make_unique<flutter::EncodableValue>(std::move(payload)));
  }
}

std::optional<LRESULT> DesktopWindowChannel::HandlePreFlutterMessage(
    HWND hwnd,
    UINT message,
    WPARAM /*wparam*/,
    LPARAM lparam) {
  if (message == WM_CLOSE) {
    if (!allow_close_) {
      InvokeNoArgs("onCloseRequested");
      return 0;
    }
    RemoveTrayIcon();
    ::DestroyWindow(hwnd);
    return 0;
  }

  if (message == kTrayCallbackMessage) {
    const UINT event = LOWORD(lparam);
    if (event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK ||
        event == NIN_SELECT) {
      InvokeNoArgs("onTrayOpen");
      return 0;
    }
    if (event == WM_RBUTTONUP || event == WM_CONTEXTMENU) {
      ShowTrayContextMenu(hwnd);
      return 0;
    }
    return 0;
  }

  if (taskbar_created_msg_ != 0 && message == taskbar_created_msg_ &&
      tray_active_) {
    static_cast<void>(::Shell_NotifyIconW(NIM_ADD, &tray_nid_));
    return 0;
  }

  return std::nullopt;
}

void DesktopWindowChannel::OnWindowSize(HWND /*hwnd*/, WPARAM wparam) {
  if (wparam != SIZE_MAXIMIZED && wparam != SIZE_RESTORED) {
    return;
  }
  if (!channel_) {
    return;
  }
  const bool is_max = (wparam == SIZE_MAXIMIZED);
  if (!has_reported_maximize_ || is_max != last_maximized_) {
    has_reported_maximize_ = true;
    last_maximized_ = is_max;
    flutter::EncodableMap payload;
    payload[flutter::EncodableValue("maximized")] =
        flutter::EncodableValue(is_max);
    channel_->InvokeMethod(
        "onMaximizeChanged",
        std::make_unique<flutter::EncodableValue>(std::move(payload)));
  }
}

void DesktopWindowChannel::HandleMethodCall(
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const std::string& method = call.method_name();
  const auto* args_map =
      call.arguments() != nullptr
          ? std::get_if<flutter::EncodableMap>(call.arguments())
          : nullptr;

  if (method == "getNativeHandle") {
    HWND hwnd = window_ != nullptr ? window_->GetHandle() : nullptr;
    const int64_t handle_val =
        static_cast<int64_t>(reinterpret_cast<intptr_t>(hwnd));
    result->Success(flutter::EncodableValue(handle_val));
    return;
  }

  if (method == "startDrag") {
    // Complete the Dart future before entering Win32's modal move loop.
    result->Success();
    if (window_ != nullptr) {
      if (HWND hwnd = window_->GetHandle()) {
        ::ReleaseCapture();
        ::SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
      }
    }
    return;
  }

  if (method == "minimize") {
    if (window_ != nullptr) {
      window_->MinimizeWindow();
    }
    result->Success();
    return;
  }

  if (method == "toggleMaximize") {
    if (window_ != nullptr) {
      window_->ToggleMaximizeWindow();
    }
    result->Success();
    return;
  }

  if (method == "isMaximized") {
    const bool is_max = window_ != nullptr && window_->IsWindowMaximized();
    result->Success(flutter::EncodableValue(is_max));
    return;
  }

  if (method == "closeWindow") {
    if (window_ != nullptr) {
      window_->HideWindow();
    }
    result->Success();
    return;
  }

  if (method == "forceQuit") {
    RemoveTrayIcon();
    allow_close_ = true;
    result->Success();
    HWND hwnd = window_ != nullptr ? window_->GetHandle() : nullptr;
    if (hwnd != nullptr) {
      // Post asynchronously so teardown never runs on Flutter's channel stack.
      ::PostMessageW(hwnd, WM_CLOSE, 0, 0);
    } else {
      ::PostQuitMessage(0);
    }
    return;
  }

  if (method == "setMiniMode") {
    const bool enabled =
        args_map != nullptr ? ReadBoolArg(*args_map, "enabled", false) : false;
    const bool always_on_top =
        args_map != nullptr ? ReadBoolArg(*args_map, "alwaysOnTop", true)
                            : true;
    if (window_ != nullptr) {
      window_->SetMiniMode(enabled, always_on_top);
      SyncMaximizeState();
    }
    result->Success();
    return;
  }

  if (method == "setAlwaysOnTop") {
    const bool enabled =
        args_map != nullptr ? ReadBoolArg(*args_map, "enabled", false) : false;
    if (window_ != nullptr) {
      window_->SetAlwaysOnTop(enabled);
    }
    result->Success();
    return;
  }

  if (method == "showAndFocus") {
    if (window_ != nullptr) {
      window_->ShowAndFocus();
    }
    result->Success();
    return;
  }

  if (method == "setTrayEnabled") {
    const bool enabled =
        args_map != nullptr ? ReadBoolArg(*args_map, "enabled", false) : false;
    const std::string open_label =
        args_map != nullptr ? ReadStringArg(*args_map, "openLabel", "Open")
                            : std::string("Open");
    const std::string quit_label =
        args_map != nullptr ? ReadStringArg(*args_map, "quitLabel", "Quit")
                            : std::string("Quit");
    if (!enabled) {
      RemoveTrayIcon();
      result->Success(flutter::EncodableValue(false));
      return;
    }
    const bool active = EnableTrayIcon(open_label, quit_label);
    result->Success(flutter::EncodableValue(active));
    return;
  }

  result->NotImplemented();
}

bool DesktopWindowChannel::EnableTrayIcon(const std::string& open_label,
                                          const std::string& quit_label) {
  std::wstring open_w = Utf16FromUtf8(open_label);
  std::wstring quit_w = Utf16FromUtf8(quit_label);
  tray_open_label_ = open_w.empty() ? std::wstring(L"Open") : std::move(open_w);
  tray_quit_label_ = quit_w.empty() ? std::wstring(L"Quit") : std::move(quit_w);

  if (tray_active_) {
    return true;
  }

  HWND hwnd = window_ != nullptr ? window_->GetHandle() : nullptr;
  if (hwnd == nullptr) {
    return false;
  }

  HINSTANCE instance = ::GetModuleHandleW(nullptr);
  HANDLE icon_handle = ::LoadImageW(
      instance, MAKEINTRESOURCEW(IDI_APP_ICON), IMAGE_ICON,
      ::GetSystemMetrics(SM_CXSMICON), ::GetSystemMetrics(SM_CYSMICON),
      LR_DEFAULTCOLOR);
  if (icon_handle != nullptr) {
    tray_icon_ = static_cast<HICON>(icon_handle);
    owns_tray_icon_ = true;
  } else {
    tray_icon_ = ::LoadIconW(instance, MAKEINTRESOURCEW(IDI_APP_ICON));
    owns_tray_icon_ = false;
  }

  tray_nid_ = {};
  tray_nid_.cbSize = sizeof(NOTIFYICONDATAW);
  tray_nid_.hWnd = hwnd;
  tray_nid_.uID = kTrayIconId;
  tray_nid_.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
  tray_nid_.uCallbackMessage = kTrayCallbackMessage;
  tray_nid_.hIcon = tray_icon_;
  static_assert(sizeof(kTrayTooltip) <= sizeof(tray_nid_.szTip),
                "Tray tooltip exceeds NOTIFYICONDATAW::szTip capacity");
  std::wmemcpy(tray_nid_.szTip, kTrayTooltip,
               sizeof(kTrayTooltip) / sizeof(wchar_t));

  tray_active_ = (::Shell_NotifyIconW(NIM_ADD, &tray_nid_) != FALSE);
  if (!tray_active_) {
    RemoveTrayIcon();
  }
  return tray_active_;
}

void DesktopWindowChannel::RemoveTrayIcon() {
  if (tray_active_) {
    static_cast<void>(::Shell_NotifyIconW(NIM_DELETE, &tray_nid_));
    tray_active_ = false;
  }
  if (tray_icon_ != nullptr && owns_tray_icon_) {
    static_cast<void>(::DestroyIcon(tray_icon_));
  }
  tray_icon_ = nullptr;
  owns_tray_icon_ = false;
}

void DesktopWindowChannel::ShowTrayContextMenu(HWND hwnd) {
  POINT pt{};
  if (::GetCursorPos(&pt) == FALSE) {
    return;
  }
  HMENU menu = ::CreatePopupMenu();
  if (menu == nullptr) {
    return;
  }
  const std::wstring& open_txt = tray_open_label_;
  const std::wstring& quit_txt = tray_quit_label_;
  ::AppendMenuW(menu, MF_STRING, kTrayMenuOpenId, open_txt.c_str());
  ::AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  ::AppendMenuW(menu, MF_STRING, kTrayMenuQuitId, quit_txt.c_str());

  ::SetForegroundWindow(hwnd);
  const UINT cmd = static_cast<UINT>(::TrackPopupMenu(
      menu, TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD | TPM_BOTTOMALIGN,
      pt.x, pt.y, 0, hwnd, nullptr));
  ::PostMessageW(hwnd, WM_NULL, 0, 0);
  ::DestroyMenu(menu);

  if (cmd == kTrayMenuOpenId) {
    InvokeNoArgs("onTrayOpen");
  } else if (cmd == kTrayMenuQuitId) {
    InvokeNoArgs("onTrayQuit");
  }
}
