#ifndef FLUTTER_LINUX_TRAY_ICON_H_
#define FLUTTER_LINUX_TRAY_ICON_H_

#include <flutter_linux/flutter_linux.h>

#include <string>

struct LinuxTrayIcon;

// Returns the directory containing the running executable, or empty on error.
std::string linux_runner_executable_dir();

// Returns true when `path` exists and is readable.
bool linux_runner_file_exists(const std::string& path);

// Allocates a tray manager bound to `channel` (non-owning; must outlive tray).
LinuxTrayIcon* linux_tray_icon_new(FlMethodChannel* channel);

// Enables or disables the dynamic AppIndicator tray icon with localized labels.
// Returns true ONLY when a live StatusNotifierWatcher host is active on D-Bus.
bool linux_tray_icon_set_enabled(LinuxTrayIcon* tray,
                                 bool enabled,
                                 const std::string& open_label,
                                 const std::string& quit_label);

// Immediately hides and tears down any active tray menu/indicator.
void linux_tray_icon_disable(LinuxTrayIcon* tray);

// Disables and frees `tray`.
void linux_tray_icon_free(LinuxTrayIcon* tray);

#endif  // FLUTTER_LINUX_TRAY_ICON_H_
