import QtQuick

Scroller {
    id: page
    property var prefs: options
    property bool showing: visible && Window.window.visible
    onShowingChanged: if (showing) options.opened(); else options.stopMic()
    contentHeight: body.height + Room.padTop + Room.padBottom
    Column {
        id: body
        x: Room.padX
        y: Room.padTop
        width: Room.inner
        spacing: 16
        Txt { role: "title"; text: "Settings" }
        Txt { role: "section"; text: "Appearance" }
        Flow {
            width: parent.width
            spacing: 8
            Repeater {
                model: app.themes
                Btn {
                    required property var modelData
                    text: modelData.name || modelData.id
                    kind: T.name === modelData.id ? "primary" : "plain"
                    onClicked: Bus.chooseDesign(modelData.id, this)
                }
            }
        }
        Txt { text: "Animations" }
        Pick {
            options: [{value:"on", label:"On"}, {value:"system", label:"Follow Windows"}, {value:"off", label:"Off"}]
            value: page.prefs.values.ui_motion
            onPicked: v => page.prefs.pick("ui_motion", v)
        }
        Txt { role: "section"; text: "Dictation" }
        Txt { text: "Hold to talk" }
        Pick { width: parent.width; options: page.prefs.holdKeys; value: page.prefs.values.hotkey_hold; onPicked: v => page.prefs.pick("hotkey_hold", v) }
        Txt { text: "Toggle recording" }
        Pick { width: parent.width; options: page.prefs.toggleKeys; value: page.prefs.values.hotkey_toggle; onPicked: v => page.prefs.pick("hotkey_toggle", v) }
        Txt { text: "Microphone" }
        Pick { width: parent.width; options: page.prefs.microphones; value: page.prefs.values.microphone; onPicked: v => page.prefs.pickMicrophone(v) }
        Btn { text: options.micTesting ? "Stop test" : "Test microphone"; onClicked: options.testMic() }
        Rectangle { visible: options.micTesting; height: 6; width: parent.width * options.micLevel; color: T.accent }
        Txt { visible: !!text; text: options.micNote; width: parent.width; wrapMode: Text.Wrap }
        Repeater {
            model: [
                ["arabic","Detect Arabic and English"], ["vad_enabled","Skip silence"],
                ["activation_sound_enabled","Play activation sound"], ["llm_cleanup_enabled","Clean up dictated text"],
                ["restore_clipboard","Restore clipboard after pasting"],
                ["","Meetings"], ["meeting_auto_detect","Detect meetings automatically"],
                ["meeting_capture_system_audio","Include computer audio"], ["meeting_save_audio","Keep audio recordings"],
                ["meeting_cleanup_enabled","Clean up transcripts"], ["meeting_summary_enabled","Summarize meetings"],
                ["","General"], ["always_on_pill","Always show dictation bar"], ["launch_at_startup","Start with Windows"],
                ["auto_check_updates","Check for updates automatically"]
            ]
            Item {
                required property var modelData
                width: body.width
                height: Math.max(label.height, 30)
                Txt { id: label; role: modelData[0] ? "body" : "section"; text: modelData[1]; width: parent.width - 64; wrapMode: Text.Wrap }
                Flip {
                    visible: !!modelData[0]
                    anchors.right: parent.right
                    Accessible.name: label.text
                    checked: !!page.prefs.values[modelData[0]]
                    onClicked: page.prefs.flip(modelData[0], checked)
                }
            }
        }
        Txt { role: "section"; text: "Backup" }
        Pick { width: parent.width; options: page.prefs.backups; value: page.prefs.backup; onPicked: v => page.prefs.pickBackup(v) }
        Btn { visible: options.backup === "folder"; text: "Choose folder"; onClicked: options.browseBackup() }
        Field { id: url; visible: options.backup === "firebase"; width: parent.width; text: options.values.firebase_url; placeholderText: "Firebase database URL" }
        Field {
            id: token
            visible: url.visible || options.backup === "github"
            width: parent.width
            echoMode: TextInput.Password
            placeholderText: "Access token"
            Connections { target: page.prefs; function onBackupChanged() { token.clear() } }
        }
        Btn { visible: token.visible; text: "Connect"; onClicked: url.visible ? options.setFirebase(url.text, token.text) : options.setGithub(token.text) }
        Txt { width: parent.width; wrapMode: Text.Wrap; quiet: true; text: options.backupText }
        Txt { role: "section"; text: "WhisperLM " + options.version }
        Btn { text: "Check for updates"; enabled: !options.checking; onClicked: options.checkUpdates() }
        Txt { width: parent.width; wrapMode: Text.Wrap; text: options.updateText }
        Btn { visible: options.updateBanner; text: "Install update"; onClicked: options.installUpdate() }
        Btn { text: "Clear dictation history"; onClicked: Bus.ask({title:"Clear history?",body:"All saved dictations will be removed.",yes:"Clear",no:"Cancel",danger:true,run:() => history.clear()}) }
    }
}
