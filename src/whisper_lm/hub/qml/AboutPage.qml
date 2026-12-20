import QtQuick

Scroller {
    id: page
    property var prefs: options
    contentHeight: body.height + Room.padTop + Room.padBottom
    Column {
        id: body
        x: Room.padX
        y: Room.padTop
        width: Room.inner
        spacing: 16
        Txt { role: "title"; text: "WhisperLM" }
        Txt { text: app.about.summary; role: "read"; width: parent.width; wrapMode: Text.Wrap }
        Txt { text: app.about.builtWith; quiet: true; width: parent.width; wrapMode: Text.Wrap }
        Flow {
            width: parent.width
            spacing: 8
            Repeater { model: app.about.links; Btn { required property var modelData; text: modelData.label; onClicked: app.openLink(modelData.url) } }
        }
        Txt { role: "section"; text: "Share WhisperLM" }
        Flow {
            width: parent.width
            spacing: 8
            Btn { text: "Copy link"; onClicked: { app.copy(app.about.website); Bus.toast("Link copied", false) } }
            Repeater { model: app.about.shares; Btn { required property var modelData; text: modelData.label; onClicked: app.openLink(modelData.url) } }
        }
        Btn {
            id: coffee
            objectName: "coffeeToggle"
            text: "Buy me a coffee"
            checkable: true
            glyph: checked ? "minus" : "down"
        }
        Column {
            visible: coffee.checked
            width: body.width
            spacing: 12
            property var coin: app.about.coins[picker.currentIndex < 0 ? 0 : picker.currentIndex]
            Txt { text: app.about.support; width: parent.width; wrapMode: Text.Wrap }
            Pick {
                id: picker
                width: Math.min(300, parent.width)
                options: app.about.coins.map(c => ({label: c.name, value: c.symbol}))
                value: app.about.coins[0].symbol
                onPicked: v => value = v
            }
            Image {
                width: 144; height: 144; smooth: false
                source: coffee.checked ? "image://art/qr/" + parent.coin.symbol : ""
                sourceSize.width: 288
            }
            Txt { width: parent.width; wrapMode: Text.WrapAnywhere; text: parent.coin.address }
            Txt { width: parent.width; wrapMode: Text.Wrap; quiet: true; text: parent.coin.note }
            Btn {
                text: "Copy " + parent.coin.symbol + " address"
                onClicked: { app.copy(parent.coin.address); Bus.toast("Address copied", false) }
            }
        }
    }
}
