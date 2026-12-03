import SwiftUI

/// Finding AetherPlay and pairing (code shown in Réglages > AetherPlay).
struct ConnectView: View {
    @ObservedObject var model: AppModel
    @State private var pin = ""
    @State private var address = ""
    @State private var triedLast = false

    // AetherPlay v1 colours.
    private let bg = Color(argb: 0xFF07070F)
    private let card = Color.white.opacity(0.07)
    private let border = Color.white.opacity(0.15)
    private let brand = LinearGradient(colors: [Color(argb: 0xFF8833EF), Color(argb: 0xFFF97202)], startPoint: .leading, endPoint: .trailing)

    var body: some View {
        ZStack {
            bg.ignoresSafeArea()
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    HStack(spacing: 12) {
                        Image("Logo").resizable().scaledToFit().frame(width: 44, height: 44)
                        (Text("Aether").foregroundColor(.white) + Text("Play").foregroundColor(Color(argb: 0xFFF97202)))
                            .font(.system(size: 28, weight: .heavy))
                    }
                    .padding(.top, 8)
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 10) {
                            Image(systemName: "wifi").foregroundColor(Color(argb: 0xFF8833EF))
                            Text("Wi-Fi").font(.system(size: 20, weight: .bold))
                        }
                        Text("Le téléphone et l'ordinateur doivent être sur le même réseau Wi-Fi (ou l'ordinateur sur le partage de connexion de l'iPhone).")
                            .font(.system(size: 13)).foregroundColor(.white.opacity(0.55))
                        statusLine
                        if model.link.status == .needPin {
                            pinForm
                        } else {
                            serverList
                        }
                    }
                    .padding(18)
                    .background(RoundedRectangle(cornerRadius: 18).fill(card))
                    .overlay(RoundedRectangle(cornerRadius: 18).stroke(border, lineWidth: 1))
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 16)
                .frame(maxWidth: 560)
                .frame(maxWidth: .infinity)
            }
        }
        .foregroundColor(.white)
        .onAppear {
            // Reconnect to the last computer once.
            if !triedLast, let s = model.lastServer {
                triedLast = true
                model.connect(s)
            }
        }
    }

    private func brandButton(_ title: String, enabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title).font(.system(size: 15, weight: .bold)).foregroundColor(.white)
                .padding(.horizontal, 18).padding(.vertical, 12)
                .background(Capsule().fill(brand).opacity(enabled ? 1 : 0.35))
        }
        .disabled(!enabled)
    }

    @ViewBuilder private var statusLine: some View {
        switch model.link.status {
        case .connecting:
            HStack { ProgressView(); Text("Connexion…") }.font(.system(size: 13))
        case let .failed(reason):
            Text(reason).font(.system(size: 13)).foregroundColor(Color(argb: 0xFFFFB84D))
        default:
            EmptyView()
        }
    }

    private var serverList: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Ordinateurs trouvés").font(.system(size: 15, weight: .bold))
            if model.discovery.servers.isEmpty {
                HStack(spacing: 8) {
                    ProgressView()
                    Text("Recherche d'AetherPlay sur le réseau…").font(.system(size: 13)).foregroundColor(.white.opacity(0.7))
                }
            }
            ScrollView {
                VStack(spacing: 8) {
                    ForEach(model.discovery.servers) { s in
                        Button { model.connect(s) } label: {
                            HStack {
                                Image(systemName: "desktopcomputer").foregroundColor(Color(argb: 0xFF8833EF))
                                VStack(alignment: .leading) {
                                    Text(s.name).font(.system(size: 15, weight: .semibold))
                                    Text(s.host).font(.system(size: 11)).foregroundColor(.white.opacity(0.6))
                                }
                                Spacer()
                                Image(systemName: "chevron.right")
                            }
                            .padding(12)
                            .background(RoundedRectangle(cornerRadius: 14).fill(Color.white.opacity(0.06)))
                            .overlay(RoundedRectangle(cornerRadius: 14).stroke(border, lineWidth: 1))
                        }
                    }
                }
            }
            .frame(maxHeight: 240)
            Text("Ou par adresse").font(.system(size: 13, weight: .semibold))
            HStack {
                TextField("192.168.1.20", text: $address)
                    .keyboardType(.numbersAndPunctuation).autocorrectionDisabled().textInputAutocapitalization(.never)
                    .padding(12).background(RoundedRectangle(cornerRadius: 12).fill(Color.white.opacity(0.06)))
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(border, lineWidth: 1))
                brandButton("Connexion", enabled: !address.isEmpty) { model.connect(address: address) }
            }
        }
    }

    private var pinForm: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Code d'appairage").font(.system(size: 15, weight: .bold))
            Text("Tape le code à 6 chiffres affiché dans AetherPlay, Réglages > AetherPlay.")
                .font(.system(size: 13)).foregroundColor(.white.opacity(0.7))
            HStack {
                TextField("123456", text: $pin)
                    .keyboardType(.numberPad).font(.system(size: 24, weight: .bold, design: .monospaced))
                    .padding(12).background(RoundedRectangle(cornerRadius: 12).fill(Color.white.opacity(0.06)))
                    .overlay(RoundedRectangle(cornerRadius: 12).stroke(border, lineWidth: 1))
                    .onChange(of: pin) { v in
                        let digits = String(v.filter(\.isNumber).prefix(6))
                        if digits != v { pin = digits }
                    }
                brandButton("Valider", enabled: pin.count == 6) {
                    model.link.sendPin(pin)
                    pin = ""
                }
            }
            Button("Annuler") { model.link.disconnect() }.foregroundColor(.white.opacity(0.7))
        }
    }
}
