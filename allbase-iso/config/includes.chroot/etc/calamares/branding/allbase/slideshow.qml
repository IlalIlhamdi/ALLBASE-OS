import QtQuick 2.0
import calamares.slideshow 1.0

Presentation {
    id: presentation

    Timer {
        interval: 8000
        running: true
        repeat: true
        onTriggered: presentation.goToNextSlide()
    }

    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#f3f6fb"

            Column {
                anchors.centerIn: parent
                spacing: 12
                width: parent.width * 0.8

                Text {
                    text: "Ringan untuk Perangkat Lama"
                    font.pixelSize: 22
                    font.bold: true
                    color: "#141b2d"
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "ALLBASE OS dirancang khusus agar cepat menyala dan tetap lancar pada laptop ber-RAM 2 hingga 4 GB dengan optimasi memori pintar aktif sejak awal."
                    font.pixelSize: 14
                    color: "#475569"
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#f3f6fb"

            Column {
                anchors.centerIn: parent
                spacing: 12
                width: parent.width * 0.8

                Text {
                    text: "Alur Kerja Akrab & Tanpa Kerumitan"
                    font.pixelSize: 22
                    font.bold: true
                    color: "#141b2d"
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Menu aplikasi rapi, pintasan papan ketik yang sudah akrab, dan aplikasi perkantoran serta peramban web siap langsung Anda pakai setelah pemasangan selesai."
                    font.pixelSize: 14
                    color: "#475569"
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#f3f6fb"

            Column {
                anchors.centerIn: parent
                spacing: 12
                width: parent.width * 0.8

                Text {
                    text: "Tampilan Modern yang Adaptif"
                    font.pixelSize: 22
                    font.bold: true
                    color: "#141b2d"
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Anda dapat beralih kapan saja antara Mode Estetik beraksen kaca lembut dan Mode Performa yang hemat daya sesuai kebutuhan harian Anda."
                    font.pixelSize: 14
                    color: "#475569"
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }
}
