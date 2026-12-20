"""Settings page: every change is saved and applied the moment it is made."""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Any, Callable, Iterable

from PySide6.QtCore import Property, QObject, QTimer, Signal, Slot

from whisper_lm import __version__
from whisper_lm.audio import AudioDeviceInfo, AudioRecorder, list_input_devices
from whisper_lm.config import AppConfig, get_project_root
from whisper_lm.hotkeys import HOLD_HOTKEY_PRESETS, TOGGLE_HOTKEY_PRESETS
from whisper_lm.sync import CloudDriveInfo, detect_cloud_drives, resolve_auto_backup_drive
from whisper_lm.themes import THEMES
from whisper_lm.updater import UpdateInfo

_logger = logging.getLogger("whisper_lm")

SWITCHES = (
    "always_on_pill",
    "launch_at_startup",
    "vad_enabled",
    "activation_sound_enabled",
    "llm_cleanup_enabled",
    "restore_clipboard",
    "meeting_auto_detect",
    "meeting_capture_system_audio",
    "meeting_save_audio",
    "meeting_cleanup_enabled",
    "meeting_summary_enabled",
    "auto_check_updates",
)
MOTION_MODES = ("on", "system", "off")
_MIC_TEST_MS = 20_000
_MME_NAME_LIMIT = 31  # Windows' oldest sound interface cuts device names off here
_MIC_ALIASES = ("microsoft sound mapper", "primary sound capture")  # both mean "the default microphone"

Choice = dict[str, Any]


def microphone_choices(devices: Iterable[AudioDeviceInfo], selected: int | None) -> list[Choice]:
    """One entry per real microphone.

    Windows offers every microphone through up to four interfaces, so the raw list shows each of them
    several times. The interface of the default microphone is used, with the longest name any interface
    gives, and a microphone chosen earlier through another interface stays in the list.
    """
    found = [device for device in devices if not device.name.lower().startswith(_MIC_ALIASES)]
    usual = next((device.hostapi_name for device in devices if device.is_default), "")
    main = [device for device in found if device.hostapi_name == usual] or found
    choices: list[Choice] = [{"value": -1, "label": "System default"}]
    for device in main:
        choices.append({"value": device.index, "label": _full_name(device.name, found)})
    if selected is not None and all(choice["value"] != selected for choice in choices):
        kept = next((device for device in devices if device.index == selected), None)
        label = f"{_full_name(kept.name, found)} ({kept.hostapi_name})" if kept else "Microphone not connected"
        choices.append({"value": selected, "label": label})
    return choices


def _full_name(name: str, devices: Iterable[AudioDeviceInfo]) -> str:
    if len(name) < _MME_NAME_LIMIT:
        return name
    return max((device.name for device in devices if device.name.startswith(name)), key=len, default=name)


class OptionsController(QObject):
    changed = Signal()
    devicesChanged = Signal()
    micChanged = Signal()
    backupChanged = Signal()
    updateChanged = Signal()
    updateOffered = Signal()  # ask once, in a dialog

    def __init__(
        self,
        get_config: Callable[[], AppConfig],
        save: Callable[..., None],
        choose_folder: Callable[[str], str],
        on_check_updates: Callable[[], None],
        on_install_update: Callable[[UpdateInfo], None],
        on_skip_update: Callable[[str], None],
        parent: QObject | None = None,
    ) -> None:
        super().__init__(parent)
        self._config = get_config
        self._save = save
        self._choose_folder = choose_folder
        self._on_check_updates = on_check_updates
        self._on_install_update = on_install_update
        self._on_skip_update = on_skip_update

        self._devices: list[AudioDeviceInfo] | None = None
        self._recorder: AudioRecorder | None = None
        self._heard = 0.0
        self._level = 0.0
        self._mic_note = ""
        self._meter = QTimer(self)
        self._meter.setInterval(40)
        self._meter.timeout.connect(self._read_level)
        self._mic_stop = QTimer(self)
        self._mic_stop.setSingleShot(True)
        self._mic_stop.setInterval(_MIC_TEST_MS)
        self._mic_stop.timeout.connect(self.stopMic)

        self._drives: list[CloudDriveInfo] | None = None
        self._backup_choice = ""  # picked on the page but still missing an address, token or folder
        self._backup_news = ""

        self._update: UpdateInfo | None = None
        self._update_hidden = False
        self._update_offered = False
        self._update_text = ""
        self._checking = False

    def sync(self) -> None:
        self.changed.emit()
        self.backupChanged.emit()

    @Slot()
    def opened(self) -> None:
        """The Settings page came on screen: look up microphones and cloud drives."""
        self._drives = None
        try:
            self._devices = list_input_devices()
        except Exception as exc:  # PortAudio raises its own error types when Windows has no sound device
            _logger.info("Could not list microphones: %s", exc)
            self._devices = []
        self.devicesChanged.emit()
        self.backupChanged.emit()

    # --- switches and simple choices ---

    @Property("QVariantMap", notify=changed)
    def values(self) -> dict[str, Any]:
        cfg = self._config()
        out: dict[str, Any] = {name: bool(getattr(cfg, name)) for name in SWITCHES}
        out.update(
            arabic=cfg.arabic_enabled,
            hotkey_hold=cfg.hotkey_hold,
            hotkey_toggle=cfg.hotkey_toggle,
            ui_motion=cfg.ui_motion,
            microphone=-1 if cfg.input_device is None else cfg.input_device,
            firebase_url=cfg.cloud_firebase_url,
            firebase_token=cfg.cloud_firebase_token,
            github_token=cfg.cloud_github_token,
            backup_folder=cfg.cloud_backup_folder,
        )
        return out

    @Slot(str, bool)
    def flip(self, name: str, on: bool) -> None:
        if name == "arabic":
            self._apply(whisper_language="auto" if on else "en")
        elif name in SWITCHES:
            self._apply(**{name: on})

    @Slot(str, str)
    def pick(self, name: str, value: str) -> None:
        allowed = {
            "hotkey_hold": [key for key, _label in HOLD_HOTKEY_PRESETS],
            "hotkey_toggle": [key for key, _label in TOGGLE_HOTKEY_PRESETS],
            "ui_motion": MOTION_MODES,
            "ui_theme": tuple(THEMES),
        }
        if value in allowed.get(name, ()):
            self._apply(**{name: value})

    def _apply(self, **changes: Any) -> None:
        cfg = self._config()
        if any(getattr(cfg, name) != value for name, value in changes.items()):
            self._save(**changes)
            self.sync()

    @Property("QVariantList", constant=True)
    def holdKeys(self) -> list[Choice]:
        return [{"value": key, "label": label} for key, label in HOLD_HOTKEY_PRESETS]

    @Property("QVariantList", constant=True)
    def toggleKeys(self) -> list[Choice]:
        return [{"value": key, "label": label if key else "Off"} for key, label in TOGGLE_HOTKEY_PRESETS]

    # --- microphone ---

    @Property("QVariantList", notify=devicesChanged)
    def microphones(self) -> list[Choice]:
        return microphone_choices(self._devices or [], self._config().input_device)

    @Slot(int)
    def pickMicrophone(self, index: int) -> None:
        testing = self._recorder is not None
        self.stopMic()
        self._apply(input_device=None if index < 0 else index)
        self.devicesChanged.emit()
        if testing:
            self.testMic()

    @Property(float, notify=micChanged)
    def micLevel(self) -> float:
        return self._level

    @Property(bool, notify=micChanged)
    def micTesting(self) -> bool:
        return self._recorder is not None

    @Property(str, notify=micChanged)
    def micNote(self) -> str:
        return self._mic_note

    @Slot()
    def testMic(self) -> None:
        """Start or stop listening to the chosen microphone. It stops by itself after 20 seconds."""
        if self._recorder is not None:
            self.stopMic()
            return
        cfg = self._config()
        recorder = AudioRecorder(sample_rate=cfg.sample_rate, device=cfg.input_device, on_level=self._hear)
        self._heard = 0.0
        try:
            recorder.start()
        except Exception as exc:  # PortAudio raises its own error types here too
            _logger.info("Microphone test failed: %s", exc)
            self._mic_note = "This microphone didn't start. Is another app using it, or is it unplugged?"
            self.micChanged.emit()
            return
        self._recorder, self._mic_note = recorder, ""
        self._meter.start()
        self._mic_stop.start()
        self.micChanged.emit()

    @Slot()
    def stopMic(self) -> None:
        if self._recorder is None:
            return
        recorder, self._recorder = self._recorder, None
        self._meter.stop()
        self._mic_stop.stop()
        recorder.stop()
        self._level = 0.0
        self.micChanged.emit()

    def _hear(self, level: float) -> None:
        self._heard = level  # called from the audio thread; the timer picks it up

    def _read_level(self) -> None:
        self._level = max(0.0, min(1.0, self._heard))
        self.micChanged.emit()

    # --- backup ---

    def _cloud_drives(self) -> list[CloudDriveInfo]:
        if self._drives is None:
            self._drives = detect_cloud_drives()
        return self._drives

    @Property("QVariantList", notify=backupChanged)
    def backups(self) -> list[Choice]:
        drives = self._cloud_drives()
        auto = resolve_auto_backup_drive(drives)
        return [
            {"value": "auto", "label": f"Automatic ({auto.display_name})" if auto else "Automatic (nothing found)"},
            *({"value": f"folder::{drive.backup_path}", "label": drive.display_name} for drive in drives),
            {"value": "folder", "label": "A folder you choose"},
            {"value": "firebase", "label": "Your Firebase database"},
            {"value": "github", "label": "A private GitHub Gist"},
            {"value": "off", "label": "Off"},
        ]

    @Property(str, notify=backupChanged)
    def backup(self) -> str:
        """The entry of `backups` in use."""
        if self._backup_choice:
            return self._backup_choice
        cfg = self._config()
        mode = (cfg.cloud_backup_mode or "auto").lower()
        if mode == "folder":
            known = f"folder::{cfg.cloud_backup_folder.strip()}"
            return known if any(f"folder::{drive.backup_path}" == known for drive in self._cloud_drives()) else "folder"
        return mode

    @Property(str, notify=backupChanged)
    def backupText(self) -> str:
        """Where copies go, or what is still missing."""
        choice, cfg = self.backup, self._config()
        if choice == "off":
            return "Off. Everything stays on this PC only."
        if choice == "firebase" and not cfg.cloud_firebase_url.strip():
            return "Paste your database address to start."
        if choice == "github" and not cfg.cloud_github_token.strip():
            return "Paste a token to start."
        if choice == "folder":
            if not cfg.cloud_backup_folder.strip():
                return "Choose a folder to start."
            if _inside(Path(cfg.cloud_backup_folder), get_project_root()):
                return "That folder belongs to WhisperLM itself, so it isn't a second copy. Pick one that syncs or is on another drive."
        if choice == "auto" and resolve_auto_backup_drive(self._cloud_drives()) is None:
            return "No Google Drive, OneDrive, Dropbox or iCloud Drive found, so everything stays on this PC only."
        return self._backup_news or "Copies your dictations, meetings and words."

    @Slot(str)
    def pickBackup(self, value: str) -> None:
        cfg = self._config()
        self._backup_news = ""
        if value.startswith("folder::"):
            self._backup_choice = ""
            self._apply(cloud_backup_mode="folder", cloud_backup_folder=value.split("::", 1)[1])
        elif value == "folder":
            self.browseBackup()
            return
        elif value in {"auto", "off"}:
            self._backup_choice = ""
            self._apply(cloud_backup_mode=value)
        elif value in {"firebase", "github"}:
            ready = cfg.cloud_firebase_url if value == "firebase" else cfg.cloud_github_token
            # Without an address or token there is nothing to connect to yet, so the old backup keeps working.
            self._backup_choice = "" if ready.strip() else value
            if ready.strip():
                self._apply(cloud_backup_mode=value)
        self.backupChanged.emit()

    @Slot()
    def browseBackup(self) -> None:
        folder = self._choose_folder(self._config().cloud_backup_folder)
        if folder:
            self._backup_choice = ""
            self._apply(cloud_backup_mode="folder", cloud_backup_folder=folder)
        self.backupChanged.emit()

    @Slot(str, str)
    def setFirebase(self, url: str, token: str) -> None:
        self._connect("firebase", url.strip(), cloud_firebase_url=url.strip(), cloud_firebase_token=token.strip())

    @Slot(str)
    def setGithub(self, token: str) -> None:
        self._connect("github", token.strip(), cloud_github_token=token.strip())

    def _connect(self, mode: str, needed: str, **changes: str) -> None:
        if needed:
            self._backup_choice = ""
            self._apply(cloud_backup_mode=mode, **changes)
        else:
            self._apply(**changes)
        self.backupChanged.emit()

    def set_backup_news(self, message: str) -> None:
        """What the last backup did, from the background sync."""
        self._backup_news = message
        self.backupChanged.emit()

    # --- updates ---

    @Property(str, constant=True)
    def version(self) -> str:
        return __version__

    @Property(str, notify=updateChanged)
    def newVersion(self) -> str:
        """The release that can be installed, or ''."""
        return self._update.version if self._update is not None else ""

    @Property(bool, notify=updateChanged)
    def updateBanner(self) -> bool:
        return self._update is not None and not self._update_hidden

    @Property(str, notify=updateChanged)
    def updateNotes(self) -> str:
        return self._update.release_notes.strip() if self._update is not None else ""

    @Property(bool, notify=updateChanged)
    def checking(self) -> bool:
        return self._checking

    @Property(str, notify=updateChanged)
    def updateText(self) -> str:
        if self._update is not None:
            return f"Version {self._update.version} is ready. You have {__version__}."
        if self._checking:
            return "Checking\u2026"
        return self._update_text or f"You have version {__version__}."

    def offer_update(self, info: UpdateInfo, ask: bool) -> None:
        self._update, self._checking = info, False
        self.updateChanged.emit()
        if ask and not self._update_offered:
            self._update_offered = True
            self.updateOffered.emit()

    def update_checked(self, message: str) -> None:
        """A check finished without finding anything to install."""
        self._checking, self._update_text = False, message
        self.updateChanged.emit()

    @Slot()
    def checkUpdates(self) -> None:
        self._checking, self._update_text = True, ""
        self.updateChanged.emit()
        self._on_check_updates()

    @Slot()
    def installUpdate(self) -> None:
        if self._update is not None:
            self._on_install_update(self._update)

    @Slot()
    def skipUpdate(self) -> None:
        if self._update is not None:
            self._update_hidden = True
            self.updateChanged.emit()
            self._on_skip_update(self._update.version)


def _inside(path: Path, folder: Path) -> bool:
    try:
        return path.resolve().is_relative_to(folder.resolve())
    except OSError:
        return False
