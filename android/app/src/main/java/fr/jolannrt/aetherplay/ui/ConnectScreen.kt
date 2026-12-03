package fr.jolannrt.aetherplay.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bluetooth
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Wifi
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.Box
import fr.jolannrt.aetherplay.Controller
import fr.jolannrt.aetherplay.R
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import fr.jolannrt.aetherplay.bt.HidGamepad
import fr.jolannrt.aetherplay.net.Link
import fr.jolannrt.aetherplay.net.Server

// AetherPlay v1 look: near-black, translucent white surfaces, violet -> orange.
private val Bg = Color(0xFF07070F)
private val Card = Color(0x12FFFFFF)
private val Border = Color(0x26FFFFFF)
private val Accent = Color(0xFF8833EF)
private val Orange = Color(0xFFF97202)
private val Muted = Color(0x8CFFFFFF)
private val Brand = Brush.horizontalGradient(listOf(Accent, Orange))

@Composable
fun ConnectScreen(
    mode: Controller.Mode,
    onMode: (Controller.Mode) -> Unit,
    servers: List<Server>,
    link: Link.Status,
    bluetooth: HidGamepad.Status,
    onConnect: (Server) -> Unit,
    onPin: (String) -> Unit,
    onMakeVisible: () -> Unit,
    onRetryBluetooth: () -> Unit,
    onOpenPad: () -> Unit,
    btEvents: List<String> = emptyList(),
    btExtended: Boolean = true,
    onBtExtended: (Boolean) -> Unit = {},
    btSerial: Boolean = true,
    onBtSerial: (Boolean) -> Unit = {},
    serverLinked: Boolean = false,
    serverUrl: String? = null,
    onServerLink: (String, String, (String?) -> Unit) -> Unit = { _, _, _ -> },
    onServerUnlink: () -> Unit = {},
) {
    Column(
        Modifier
            .fillMaxSize()
            .background(Bg)
            .padding(horizontal = 24.dp, vertical = 16.dp),
    ) {
        // Logo, then the one way to the computer (never both: two players, mixed inputs).
        Row(verticalAlignment = Alignment.CenterVertically) {
            Image(painterResource(R.drawable.logo), null, Modifier.size(40.dp))
            Spacer(Modifier.width(10.dp))
            Text(
                buildAnnotatedString {
                    append("Aether")
                    withStyle(SpanStyle(brush = Brand)) { append("Play") }
                },
                color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.ExtraBold,
            )
        }
        Spacer(Modifier.height(14.dp))
        ModeSwitch(mode, onMode)
        Spacer(Modifier.height(14.dp))
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(20.dp)) {
        // Wi-Fi: find AetherPlay, pair with the code it shows.
        if (mode == Controller.Mode.WIFI) Column(
            Modifier
                .weight(1f)
                .background(Card, RoundedCornerShape(18.dp))
                .border(1.dp, Border, RoundedCornerShape(18.dp))
                .padding(20.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            Header(Icons.Filled.Wifi, "Wi-Fi", "Trouve AetherPlay sur le réseau et adapte la manette au jeu lancé.")
            Spacer(Modifier.height(12.dp))
            when (link) {
                is Link.Status.Connected -> Line("Connecté à ${link.server}", Accent)
                is Link.Status.Connecting -> Line("Connexion…", Muted)
                is Link.Status.Failed -> Line(link.reason, Color(0xFFFF6B6B))
                is Link.Status.NeedPin -> PinEntry(onPin)
                Link.Status.Disconnected -> {}
            }
            Spacer(Modifier.height(8.dp))
            if (servers.isEmpty()) {
                Line("Recherche d'AetherPlay… (même réseau Wi-Fi que l'ordinateur, AetherPlay ouvert)", Muted)
                Spacer(Modifier.height(6.dp))
                Line(
                    "Réseau d'école ou public ? Les appareils y sont souvent isolés. Branche le téléphone en USB et active " +
                        "le partage de connexion USB (ou connecte l'ordinateur au point d'accès du téléphone), puis tape " +
                        "l'adresse affichée dans AetherPlay (Réglages > AetherPlay > Manette Android) ci-dessous. " +
                        "Le Bluetooth (sélecteur en haut), lui, marche sur tous les réseaux.",
                    Color(0xFFFFB84D),
                )
            }
            servers.forEach { s ->
                Row(
                    Modifier
                        .fillMaxWidth()
                        .padding(vertical = 4.dp)
                        .background(Card, RoundedCornerShape(12.dp))
                        .border(1.dp, Border, RoundedCornerShape(12.dp))
                        .clickable { onConnect(s) }
                        .padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Filled.Computer, null, tint = Accent)
                    Spacer(Modifier.width(10.dp))
                    Column {
                        Text(s.name, color = Color.White, fontWeight = FontWeight.SemiBold)
                        Text("${s.host}:${s.port}", color = Muted, fontSize = 12.sp)
                    }
                }
            }
            ManualEntry(onConnect)
            Spacer(Modifier.height(20.dp))
            BrandButton("Afficher la manette", onOpenPad, Modifier.fillMaxWidth())
        }

        // Bluetooth: the computer sees the phone as a wireless controller.
        if (mode == Controller.Mode.BLUETOOTH) Column(
            Modifier
                .weight(1f)
                .background(Card, RoundedCornerShape(18.dp))
                .border(1.dp, Border, RoundedCornerShape(18.dp))
                .padding(20.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            Header(Icons.Filled.Bluetooth, "Bluetooth", "Le téléphone devient une vraie manette pour les jeux, sur Windows, Mac et SteamOS.")
            Spacer(Modifier.height(12.dp))
            when (bluetooth) {
                is HidGamepad.Status.Connected -> Line("Manette connectée à ${bluetooth.host}", Accent)
                HidGamepad.Status.Ready -> {
                    Line("Prête. Première fois : rends le téléphone visible, puis sur l'ordinateur ouvre les réglages Bluetooth > Ajouter un appareil et choisis ce téléphone (il apparaît sous son propre nom).", Muted)
                    Spacer(Modifier.height(8.dp))
                    OutlinedButton(onClick = onMakeVisible) { Text("Rendre le téléphone visible") }
                }
                HidGamepad.Status.Starting -> Line("Démarrage…", Muted)
                is HidGamepad.Status.Unavailable -> {
                    Line("${bluetooth.reason}. Active le Bluetooth du téléphone, ou passe en Wi-Fi (sélecteur en haut).", Color(0xFFFFB84D))
                    Spacer(Modifier.height(8.dp))
                    OutlinedButton(onClick = onRetryBluetooth) { Text("Réessayer") }
                }
            }
            Spacer(Modifier.height(12.dp))
            ServerCard(serverLinked, serverUrl, onServerLink, onServerUnlink)
            Spacer(Modifier.height(12.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Infos de jeu par Bluetooth (Windows)", color = Color.White, fontSize = 14.sp)
                    Text(
                        "Console, jaquette et numéro de joueur sans Wi-Fi, par un canal série à côté de la manette. " +
                            "Désactivé : le téléphone n'annonce que la manette.",
                        color = Muted, fontSize = 12.sp,
                    )
                }
                Switch(checked = btSerial, onCheckedChange = onBtSerial)
            }
            Spacer(Modifier.height(12.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Infos AetherPlay par Bluetooth (expérimental)", color = Color.White, fontSize = 14.sp)
                    Text(
                        "Console du jeu et numéro de joueur sans Wi-Fi. Certains ordinateurs refusent cette manette : si la liaison décroche, désactive. " +
                            "Après un changement, supprime le téléphone des appareils Bluetooth de l'ordinateur et associe-le de nouveau.",
                        color = Muted, fontSize = 12.sp,
                    )
                }
                Switch(checked = btExtended, onCheckedChange = onBtExtended)
            }
            if (btEvents.isNotEmpty()) {
                Spacer(Modifier.height(10.dp))
                Text("Journal Bluetooth", color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                btEvents.reversed().forEach { Text(it, color = Muted, fontSize = 11.sp) }
            }
            Spacer(Modifier.height(20.dp))
            BrandButton("Afficher la manette", onOpenPad, Modifier.fillMaxWidth())
        }
        }
    }
}

/** Wi-Fi | Bluetooth: the link used, one at a time. */
@Composable
private fun ModeSwitch(mode: Controller.Mode, onMode: (Controller.Mode) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .background(Card, RoundedCornerShape(50))
            .border(1.dp, Border, RoundedCornerShape(50))
            .padding(4.dp),
    ) {
        listOf(
            Triple(Controller.Mode.WIFI, Icons.Filled.Wifi, "Wi-Fi"),
            Triple(Controller.Mode.BLUETOOTH, Icons.Filled.Bluetooth, "Bluetooth"),
        ).forEach { (m, icon, label) ->
            val on = m == mode
            Row(
                Modifier
                    .weight(1f)
                    .then(if (on) Modifier.background(Brand, RoundedCornerShape(50)) else Modifier)
                    .clickable(enabled = !on) { onMode(m) }
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                Icon(icon, null, tint = if (on) Color.White else Muted, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(label, color = if (on) Color.White else Muted, fontSize = 14.sp, fontWeight = FontWeight.Bold)
            }
        }
    }
}

/** Main action: violet -> orange pill. */
@Composable
private fun BrandButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Box(
        modifier
            .background(if (enabled) Brand else Brush.horizontalGradient(listOf(Card, Card)), RoundedCornerShape(50))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, color = if (enabled) Color.White else Muted, fontSize = 15.sp, fontWeight = FontWeight.Bold)
    }
}

/** Link to the RomM server: game info without a network link to AetherPlay. */
@Composable
private fun ServerCard(
    linked: Boolean,
    url: String?,
    onLink: (String, String, (String?) -> Unit) -> Unit,
    onUnlink: () -> Unit,
) {
    Text("Serveur RomM (Bluetooth seul)", color = Color.White, fontSize = 14.sp)
    if (linked) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Relié à ${url ?: "RomM"} : jeu en cours et numéro de joueur lus sur le serveur.", color = Accent, fontSize = 12.sp, modifier = Modifier.weight(1f))
            OutlinedButton(onClick = onUnlink) { Text("Délier") }
        }
        return
    }
    Text(
        "Sans réseau commun avec l'ordinateur, le téléphone lit le jeu en cours sur ton serveur. Dans AetherPlay : " +
            "Réglages > AetherPlay > Manette Android > Générer un code, puis tape ici l'adresse et le code.",
        color = Muted, fontSize = 12.sp,
    )
    var server by remember { mutableStateOf(url ?: "") }
    var code by remember { mutableStateOf("") }
    var message by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    OutlinedTextField(server, { server = it.trim() }, label = { Text("Adresse du serveur RomM") }, singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri), modifier = Modifier.fillMaxWidth())
    Row(verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(code, { code = it.trim() }, label = { Text("Code") }, singleLine = true, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(8.dp))
        Button(
            onClick = {
                busy = true
                message = null
                onLink(server, code) { error -> busy = false; message = error?.let { "Échec : $it" } }
            },
            enabled = !busy && server.isNotEmpty() && code.isNotEmpty(),
            colors = ButtonDefaults.buttonColors(containerColor = Accent),
        ) { Text("Relier") }
    }
    message?.let { Text(it, color = Color(0xFFFF6B6B), fontSize = 12.sp) }
}

@Composable
private fun Header(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, subtitle: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, tint = Accent)
        Spacer(Modifier.width(8.dp))
        Text(title, color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold)
    }
    Text(subtitle, color = Muted, fontSize = 13.sp)
}

@Composable
private fun Line(text: String, color: Color) = Text(text, color = color, fontSize = 14.sp)

@Composable
private fun PinEntry(onPin: (String) -> Unit) {
    var pin by remember { mutableStateOf("") }
    Line("Tape le code affiché dans AetherPlay (Réglages > AetherPlay > Manette Android).", Color.White)
    Row(verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(
            pin, { pin = it.filter(Char::isDigit).take(6) },
            label = { Text("Code") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
            modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        Button(onClick = { onPin(pin) }, enabled = pin.length == 6,
            colors = ButtonDefaults.buttonColors(containerColor = Accent)) { Text("Valider") }
    }
}

@Composable
private fun ManualEntry(onConnect: (Server) -> Unit) {
    var host by remember { mutableStateOf("") }
    Spacer(Modifier.height(12.dp))
    Row(verticalAlignment = Alignment.CenterVertically) {
        OutlinedTextField(
            host, { host = it.trim() },
            label = { Text("Ou adresse IP de l'ordinateur") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        OutlinedButton(onClick = {
            val (h, p) = host.split(':').let { it[0] to (it.getOrNull(1)?.toIntOrNull() ?: fr.jolannrt.aetherplay.net.Discovery.DEFAULT_PORT) }
            onConnect(Server(h, h, p))
        }, enabled = host.isNotEmpty()) { Text("Connexion") }
    }
}
