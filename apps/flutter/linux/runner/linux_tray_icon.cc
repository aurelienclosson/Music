#include "linux_tray_icon.h"

#include <dlfcn.h>
#include <gio/gio.h>
#include <gtk/gtk.h>
#include <limits.h>
#include <unistd.h>

namespace {

constexpr char kStatusNotifierWatcherBusName[] =
    "org.kde.StatusNotifierWatcher";
constexpr gint kAppIndicatorCategoryApplicationStatus = 0;
constexpr gint kAppIndicatorStatusPassive = 0;
constexpr gint kAppIndicatorStatusActive = 1;
constexpr gint kDbusTimeoutMs = 500;

struct AppIndicator;

using AppIndicatorNewFn = AppIndicator* (*)(const gchar*, const gchar*, gint);
using AppIndicatorNewWithPathFn = AppIndicator* (*)(const gchar*,
                                                    const gchar*,
                                                    gint,
                                                    const gchar*);
using AppIndicatorSetStatusFn = void (*)(AppIndicator*, gint);
using AppIndicatorSetMenuFn = void (*)(AppIndicator*, GtkMenu*);
using AppIndicatorSetTitleFn = void (*)(AppIndicator*, const gchar*);
using AppIndicatorSetSecondaryActivateTargetFn = void (*)(AppIndicator*,
                                                          GtkWidget*);

struct AppIndicatorApi {
  bool initialized = false;
  bool available = false;
  void* library_handle = nullptr;  // Process-lifetime (never dlclose GType lib)
  AppIndicatorNewFn new_fn = nullptr;
  AppIndicatorNewWithPathFn new_with_path_fn = nullptr;
  AppIndicatorSetStatusFn set_status_fn = nullptr;
  AppIndicatorSetMenuFn set_menu_fn = nullptr;
  AppIndicatorSetTitleFn set_title_fn = nullptr;
  AppIndicatorSetSecondaryActivateTargetFn set_secondary_activate_fn = nullptr;
};

AppIndicatorApi& GetAppIndicatorApi() {
  static AppIndicatorApi api;
  if (api.initialized) {
    return api;
  }
  api.initialized = true;

  // Never dlclose: AppIndicator registers a permanent GLib GType on load.
  api.library_handle =
      dlopen("libayatana-appindicator3.so.1", RTLD_LAZY | RTLD_LOCAL);
  if (api.library_handle == nullptr) {
    api.library_handle =
        dlopen("libappindicator3.so.1", RTLD_LAZY | RTLD_LOCAL);
  }
  if (api.library_handle == nullptr) {
    return api;
  }

  api.new_fn = reinterpret_cast<AppIndicatorNewFn>(
      dlsym(api.library_handle, "app_indicator_new"));
  api.new_with_path_fn = reinterpret_cast<AppIndicatorNewWithPathFn>(
      dlsym(api.library_handle, "app_indicator_new_with_path"));
  api.set_status_fn = reinterpret_cast<AppIndicatorSetStatusFn>(
      dlsym(api.library_handle, "app_indicator_set_status"));
  api.set_menu_fn = reinterpret_cast<AppIndicatorSetMenuFn>(
      dlsym(api.library_handle, "app_indicator_set_menu"));
  api.set_title_fn = reinterpret_cast<AppIndicatorSetTitleFn>(
      dlsym(api.library_handle, "app_indicator_set_title"));
  api.set_secondary_activate_fn =
      reinterpret_cast<AppIndicatorSetSecondaryActivateTargetFn>(
          dlsym(api.library_handle,
                "app_indicator_set_secondary_activate_target"));

  api.available =
      api.set_status_fn != nullptr && api.set_menu_fn != nullptr &&
      (api.new_with_path_fn != nullptr || api.new_fn != nullptr);
  return api;
}

bool HasStatusNotifierWatcher() {
  g_autoptr(GError) error = nullptr;
  g_autoptr(GDBusConnection) bus =
      g_bus_get_sync(G_BUS_TYPE_SESSION, nullptr, &error);
  if (bus == nullptr) {
    return false;
  }
  g_autoptr(GVariant) reply = g_dbus_connection_call_sync(
      bus, "org.freedesktop.DBus", "/org/freedesktop/DBus",
      "org.freedesktop.DBus", "NameHasOwner",
      g_variant_new("(s)", kStatusNotifierWatcherBusName),
      G_VARIANT_TYPE("(b)"), G_DBUS_CALL_FLAGS_NONE, kDbusTimeoutMs, nullptr,
      &error);
  if (reply == nullptr) {
    return false;
  }
  gboolean has_owner = FALSE;
  g_variant_get(reply, "(b)", &has_owner);
  return has_owner != FALSE;
}

}  // namespace

struct LinuxTrayIcon {
  FlMethodChannel* channel = nullptr;      // Non-owning
  AppIndicator* indicator = nullptr;       // Owning GObject
  GtkWidget* menu = nullptr;               // Owned widget
  GtkWidget* open_item = nullptr;          // Child of menu
  GtkWidget* quit_item = nullptr;          // Child of menu
  gulong open_signal_id = 0;
  gulong quit_signal_id = 0;
  bool active = false;
};

namespace {

void OnTrayOpenActivated(GtkMenuItem* /*item*/, gpointer user_data) {
  auto* tray = static_cast<LinuxTrayIcon*>(user_data);
  if (tray->channel != nullptr) {
    fl_method_channel_invoke_method(tray->channel, "onTrayOpen", nullptr,
                                    nullptr, nullptr, nullptr);
  }
}

void OnTrayQuitActivated(GtkMenuItem* /*item*/, gpointer user_data) {
  auto* tray = static_cast<LinuxTrayIcon*>(user_data);
  if (tray->channel != nullptr) {
    fl_method_channel_invoke_method(tray->channel, "onTrayQuit", nullptr,
                                    nullptr, nullptr, nullptr);
  }
}

}  // namespace

std::string linux_runner_executable_dir() {
  char buf[PATH_MAX];
  const ssize_t len = readlink("/proc/self/exe", buf, sizeof(buf) - 1);
  if (len <= 0) {
    return std::string();
  }
  buf[len] = '\0';
  std::string path(buf);
  const std::string::size_type slash = path.find_last_of('/');
  if (slash == std::string::npos) {
    return std::string();
  }
  return path.substr(0, slash);
}

bool linux_runner_file_exists(const std::string& path) {
  return !path.empty() && access(path.c_str(), R_OK) == 0;
}

LinuxTrayIcon* linux_tray_icon_new(FlMethodChannel* channel) {
  auto* tray = new LinuxTrayIcon();
  tray->channel = channel;
  return tray;
}

void linux_tray_icon_disable(LinuxTrayIcon* tray) {
  if (tray == nullptr) {
    return;
  }
  AppIndicatorApi& api = GetAppIndicatorApi();
  if (tray->indicator != nullptr && api.set_status_fn != nullptr) {
    api.set_status_fn(tray->indicator, kAppIndicatorStatusPassive);
  }
  if (tray->open_item != nullptr && tray->open_signal_id != 0) {
    g_signal_handler_disconnect(tray->open_item, tray->open_signal_id);
    tray->open_signal_id = 0;
  }
  if (tray->quit_item != nullptr && tray->quit_signal_id != 0) {
    g_signal_handler_disconnect(tray->quit_item, tray->quit_signal_id);
    tray->quit_signal_id = 0;
  }
  if (tray->menu != nullptr) {
    gtk_widget_destroy(tray->menu);
    tray->menu = nullptr;
  }
  tray->open_item = nullptr;
  tray->quit_item = nullptr;
  g_clear_object(&tray->indicator);
  tray->active = false;
}

bool linux_tray_icon_set_enabled(LinuxTrayIcon* tray,
                                 bool enabled,
                                 const std::string& open_label,
                                 const std::string& quit_label) {
  if (tray == nullptr) {
    return false;
  }
  if (!enabled) {
    linux_tray_icon_disable(tray);
    return false;
  }

  AppIndicatorApi& api = GetAppIndicatorApi();
  if (!api.available || !HasStatusNotifierWatcher()) {
    linux_tray_icon_disable(tray);
    return false;
  }

  if (tray->active && tray->indicator != nullptr) {
    if (tray->open_item != nullptr) {
      gtk_menu_item_set_label(GTK_MENU_ITEM(tray->open_item),
                              open_label.c_str());
    }
    if (tray->quit_item != nullptr) {
      gtk_menu_item_set_label(GTK_MENU_ITEM(tray->quit_item),
                              quit_label.c_str());
    }
    api.set_status_fn(tray->indicator, kAppIndicatorStatusActive);
    return true;
  }

  const std::string exe_dir = linux_runner_executable_dir();
  const std::string icon_dir =
      exe_dir.empty() ? std::string()
                      : exe_dir + "/data/flutter_assets/assets/icons";

  AppIndicator* indicator = nullptr;
  if (api.new_with_path_fn != nullptr && !icon_dir.empty()) {
    if (linux_runner_file_exists(icon_dir + "/32x32.png")) {
      indicator = api.new_with_path_fn("com.seaow.music", "32x32",
                                       kAppIndicatorCategoryApplicationStatus,
                                       icon_dir.c_str());
    } else if (linux_runner_file_exists(icon_dir + "/icon.png")) {
      indicator = api.new_with_path_fn("com.seaow.music", "icon",
                                       kAppIndicatorCategoryApplicationStatus,
                                       icon_dir.c_str());
    }
  }
  if (indicator == nullptr && api.new_fn != nullptr) {
    indicator = api.new_fn("com.seaow.music", "audio-x-generic",
                           kAppIndicatorCategoryApplicationStatus);
  }
  if (indicator == nullptr) {
    return false;
  }

  GtkWidget* menu = gtk_menu_new();
  GtkWidget* open_item = gtk_menu_item_new_with_label(open_label.c_str());
  GtkWidget* separator = gtk_separator_menu_item_new();
  GtkWidget* quit_item = gtk_menu_item_new_with_label(quit_label.c_str());

  tray->open_signal_id = g_signal_connect(
      open_item, "activate", G_CALLBACK(OnTrayOpenActivated), tray);
  tray->quit_signal_id = g_signal_connect(
      quit_item, "activate", G_CALLBACK(OnTrayQuitActivated), tray);

  gtk_menu_shell_append(GTK_MENU_SHELL(menu), open_item);
  gtk_menu_shell_append(GTK_MENU_SHELL(menu), separator);
  gtk_menu_shell_append(GTK_MENU_SHELL(menu), quit_item);
  gtk_widget_show_all(menu);

  if (api.set_title_fn != nullptr) {
    api.set_title_fn(indicator, "Seaow Music");
  }
  api.set_menu_fn(indicator, GTK_MENU(menu));
  if (api.set_secondary_activate_fn != nullptr) {
    api.set_secondary_activate_fn(indicator, open_item);
  }
  api.set_status_fn(indicator, kAppIndicatorStatusActive);

  tray->indicator = indicator;
  tray->menu = menu;
  tray->open_item = open_item;
  tray->quit_item = quit_item;
  tray->active = true;
  return true;
}

void linux_tray_icon_free(LinuxTrayIcon* tray) {
  if (tray == nullptr) {
    return;
  }
  linux_tray_icon_disable(tray);
  tray->channel = nullptr;
  delete tray;
}
