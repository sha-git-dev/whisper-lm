"""Settings page logic: instant saving, microphones, backup choices and updates."""

from __future__ import annotations

from dataclasses import replace
from pathlib import Path

import pytest
from PySide6.QtWidgets import QApplication

from whisper_lm import __version__
from whisper_lm.audio import AudioDeviceInfo
from whisper_lm.config import AppConfig, get_project_root
from whisper_lm.hub import options
from whisper_lm.hub.options import SWITCHES, OptionsController, microphone_choices
from whisper_lm.sync import CloudDriveInfo
from whisper_lm.updater import UpdateInfo


def _device(index: int, name: str, api: str, default: bool = False) -> AudioDeviceInfo:
    return AudioDeviceInfo(index=index, name=name, hostapi_name=api, default_samplerate=48000.0, is_default=default)


MICS = [
    _device(0, "Microsoft Sound Mapper - Input", "MME"),
    _device(1, "Microphone (Studio Desk Microph", "MME", default=True),
    _device(2, "Headset (Buds)", "MME"),
    _device(7, "Primary Sound Capture Driver", "Windows DirectSound"),
    _device(8, "Microphone (Studio Desk Microphone Pro)", "Windows DirectSound"),
    _device(12, "Microphone (Studio Desk Microphone Pro)", "Windows WASAPI"),
    _device(13, "Headset (Buds)", "Windows WASAPI"),
]


class _Desk:
    def __init__(self, **config) -> None:
        QApplication.instance() or QApplication([])
        self.cfg = AppConfig(**config)
        self.saved: list[dict] = []
        self.calls: list[tuple] = []
        self.folder = ""
        self.page = OptionsController(
            get_config=lambda: self.cfg,
            save=self._save,
            choose_folder=lambda start: self.calls.append(("browse", start)) or self.folder,
            on_check_updates=lambda: self.calls.append(("check",)),
            on_install_update=lambda info: self.calls.append(("install", info.version)),
            on_skip_update=lambda version: self.calls.append(("skip", version)),
        )

    def _save(self, **changes) -> None:
        self.cfg = replace(self.cfg, **changes)
        self.saved.append(changes)


@pytest.fixture(autouse=True)
def _no_real_devices(monkeypatch) -> None:
    monkeypatch.setattr(options, "list_input_devices", lambda: list(MICS))
    monkeypatch.setattr(options, "detect_cloud_drives", lambda: [])


def test_every_switch_saves_at_once_and_only_when_it_changes() -> None:
    desk = _Desk()
    for name in SWITCHES:
        before = getattr(desk.cfg, name)
        desk.page.flip(name, before)
        assert desk.saved == []
        desk.page.flip(name, not before)
        assert desk.saved == [{name: not before}] and desk.page.values[name] is (not before)
        desk.saved.clear()


def test_arabic_switch_and_unknown_names() -> None:
    desk = _Desk()
    desk.page.flip("arabic", True)
    assert desk.cfg.whisper_language == "auto" and desk.page.values["arabic"] is True
    desk.page.flip("arabic", False)
    assert desk.cfg.whisper_language == "en"
    desk.saved.clear()
    desk.page.flip("cloud_github_token", True)
    desk.page.pick("whisper_port", "1")
    desk.page.pick("hotkey_hold", "ctrl+nonsense")
    assert desk.saved == []


def test_shortcuts_and_motion() -> None:
    desk = _Desk()
    desk.page.pick("hotkey_hold", "f9")
    desk.page.pick("hotkey_toggle", "")
    desk.page.pick("ui_motion", "off")
    assert (desk.cfg.hotkey_hold, desk.cfg.hotkey_toggle, desk.cfg.ui_motion) == ("f9", "", "off")
    assert {"value": "", "label": "Off"} in desk.page.toggleKeys


def test_each_microphone_is_listed_once_with_its_full_name() -> None:
    assert microphone_choices(MICS, None) == [
        {"value": -1, "label": "System default"},
        {"value": 1, "label": "Microphone (Studio Desk Microphone Pro)"},
        {"value": 2, "label": "Headset (Buds)"},
    ]


def test_microphone_chosen_through_another_interface_stays() -> None:
    assert microphone_choices(MICS, 13)[-1] == {"value": 13, "label": "Headset (Buds) (Windows WASAPI)"}
    assert microphone_choices(MICS, 99)[-1] == {"value": 99, "label": "Microphone not connected"}
    assert microphone_choices([], None) == [{"value": -1, "label": "System default"}]


def test_choosing_a_microphone() -> None:
    desk = _Desk()
    desk.page.opened()
    desk.page.pickMicrophone(2)
    assert desk.cfg.input_device == 2 and desk.page.values["microphone"] == 2
    desk.page.pickMicrophone(-1)
    assert desk.cfg.input_device is None


def test_mic_check_starts_stops_and_explains_a_failure(monkeypatch) -> None:
    class _Recorder:
        fail = False
        log: list[str] = []

        def __init__(self, sample_rate, device, on_level) -> None:
            self.on_level = on_level

        def start(self) -> None:
            if self.fail:
                raise RuntimeError("busy")
            self.log.append("start")

        def stop(self) -> None:
            self.log.append("stop")

    monkeypatch.setattr(options, "AudioRecorder", _Recorder)
    desk = _Desk()
    desk.page.testMic()
    assert desk.page.micTesting
    desk.page._recorder.on_level(0.6)
    desk.page._read_level()
    assert desk.page.micLevel == pytest.approx(0.6)
    desk.page.testMic()
    assert not desk.page.micTesting and desk.page.micLevel == 0.0 and _Recorder.log == ["start", "stop"]
    _Recorder.fail = True
    desk.page.testMic()
    assert not desk.page.micTesting and "didn't start" in desk.page.micNote


def test_backup_to_a_found_drive(monkeypatch, tmp_path: Path) -> None:
    drive = CloudDriveInfo("google_drive", "Google Drive", tmp_path)
    monkeypatch.setattr(options, "detect_cloud_drives", lambda: [drive])
    desk = _Desk()
    assert desk.page.backups[0]["label"] == "Automatic (Google Drive)" and desk.page.backup == "auto"
    desk.page.pickBackup(desk.page.backups[1]["value"])
    assert desk.cfg.cloud_backup_mode == "folder" and desk.cfg.cloud_backup_folder == str(drive.backup_path)
    assert desk.page.backup == f"folder::{drive.backup_path}"
    desk.page.set_backup_news("Synced to Google Drive")
    assert desk.page.backupText == "Synced to Google Drive"


def test_choosing_a_folder_or_cancelling(tmp_path: Path) -> None:
    desk = _Desk()
    desk.page.pickBackup("folder")
    assert desk.calls == [("browse", "")] and desk.saved == [] and desk.page.backup == "auto"
    desk.folder = str(tmp_path)
    desk.page.pickBackup("folder")
    assert desk.cfg.cloud_backup_mode == "folder" and desk.page.backup == "folder"


def test_backing_up_into_the_app_itself_is_called_out() -> None:
    desk = _Desk(cloud_backup_mode="folder", cloud_backup_folder=str(get_project_root() / "dist"))
    assert "isn't a second copy" in desk.page.backupText


def test_online_backup_waits_for_its_address_or_token() -> None:
    desk = _Desk(cloud_backup_mode="off")
    desk.page.pickBackup("firebase")
    assert desk.page.backup == "firebase" and desk.saved == [] and "Paste your database" in desk.page.backupText
    desk.page.setFirebase(" https://x.firebaseio.com ", " secret ")
    assert (desk.cfg.cloud_backup_mode, desk.cfg.cloud_firebase_url, desk.cfg.cloud_firebase_token) == (
        "firebase",
        "https://x.firebaseio.com",
        "secret",
    )
    desk.page.pickBackup("github")
    assert desk.cfg.cloud_backup_mode == "firebase" and desk.page.backup == "github"
    desk.page.setGithub("ghp_x")
    assert desk.cfg.cloud_backup_mode == "github" and desk.page.backup == "github"
    desk.page.pickBackup("off")
    assert desk.cfg.cloud_backup_mode == "off" and desk.cfg.cloud_github_token == "ghp_x"


def _release(version: str = "9.9.9") -> UpdateInfo:
    return UpdateInfo(version, f"v{version}", "Faster.\n", "Setup.exe", "https://example.com/x", 1)


def test_update_is_offered_once_and_can_be_skipped() -> None:
    desk = _Desk()
    asked: list[bool] = []
    desk.page.updateOffered.connect(lambda: asked.append(True))
    desk.page.offer_update(_release(), ask=False)
    assert asked == [] and desk.page.updateBanner and desk.page.newVersion == "9.9.9"
    desk.page.offer_update(_release(), ask=True)
    desk.page.offer_update(_release(), ask=True)
    assert asked == [True] and desk.page.updateNotes == "Faster."
    desk.page.installUpdate()
    desk.page.skipUpdate()
    assert desk.calls == [("install", "9.9.9"), ("skip", "9.9.9")] and not desk.page.updateBanner


def test_checking_for_updates_says_what_happened() -> None:
    desk = _Desk()
    assert __version__ in desk.page.updateText
    desk.page.checkUpdates()
    assert desk.page.checking and desk.calls == [("check",)]
    desk.page.update_checked("WhisperLM is up to date")
    assert not desk.page.checking and desk.page.updateText == "WhisperLM is up to date"
