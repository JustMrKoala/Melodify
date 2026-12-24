package com.justmrkoala.melodify.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.justmrkoala.melodify.core.*
import java.io.File

val Bg = Color(0xFF0B0B0F)
val Panel = Color(0xFF111116)
val Card = Color(0xFF18181F)
val CardHi = Color(0xFF24242E)
val TextMain = Color(0xFFF4F4F7)
val TextDim = Color(0xFFA6A6B4)
val Violet = Color(0xFF7B61FF)
val Pink = Color(0xFFFF4F8B)
val Danger = Color(0xFFEF4444)
val Good = Color(0xFF22C55E)

val ACCENTS = listOf(0xFF7B61FF, 0xFFFF4F8B, 0xFF1DB954, 0xFF3B82F6, 0xFF0EA5E9, 0xFF14B8A6, 0xFFEC4899, 0xFFF97316, 0xFFEF4444, 0xFFEAB308)
    .map { it.toInt() }

@Composable
fun MelodifyTheme(accent: Color, content: @Composable () -> Unit) = MaterialTheme(
    colorScheme = darkColorScheme(
        primary = accent, onPrimary = Color.White, secondary = accent, secondaryContainer = accent.copy(alpha = 0.25f),
        onSecondaryContainer = TextMain, background = Bg, onBackground = TextMain, surface = Bg, onSurface = TextMain,
        surfaceVariant = Card, onSurfaceVariant = TextDim, surfaceContainer = Panel, surfaceContainerLow = Panel,
        surfaceContainerHigh = Card, surfaceContainerHighest = CardHi, outline = Color(0xFF3A3A48), outlineVariant = Color(0xFF282832), error = Danger,
    ),
    content = content,
)

/** Square cover from a file on the phone or a web address. */
@Composable
fun Cover(source: String?, size: Dp?, modifier: Modifier = Modifier, shape: Shape = RoundedCornerShape(8.dp)) {
    Box(
        (if (size != null) modifier.size(size) else modifier).clip(shape)
            .background(Brush.linearGradient(listOf(Violet.copy(alpha = 0.35f), Pink.copy(alpha = 0.35f)))),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Rounded.MusicNote, null, tint = Color.White.copy(alpha = 0.5f))
        if (!source.isNullOrEmpty()) {
            AsyncImage(if (source.startsWith("/")) File(source) else source, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
    }
}

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}) {
    Row(modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 20.dp, bottom = 6.dp).heightIn(min = 36.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), fontSize = 20.sp, fontWeight = FontWeight.Bold)
        if (action != null) TextButton(onAction) { Text(action, color = TextDim) }
    }
}

@Composable
fun Hint(icon: ImageVector, title: String, text: String, button: String? = null, onClick: () -> Unit = {}) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 48.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icon, null, Modifier.size(48.dp), tint = TextDim)
        Spacer(Modifier.height(12.dp))
        Text(title, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        Text(text, color = TextDim, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (button != null) {
            Spacer(Modifier.height(16.dp))
            Button(onClick) { Text(button) }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Row(cover: String?, title: String, sub: String, highlight: Boolean, onClick: () -> Unit, onLong: () -> Unit, end: @Composable RowScope.() -> Unit) {
    Row(
        Modifier.fillMaxWidth().combinedClickable(onClick = onClick, onLongClick = onLong).padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(cover, 52.dp)
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 16.sp, color = if (highlight) MaterialTheme.colorScheme.primary else TextMain)
            Text(sub, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 13.sp, color = TextDim)
        }
        end()
    }
}

/** A song in the library. */
@Composable
fun SongRow(m: AppModel, s: Song, playing: Boolean, playlist: String? = null, onClick: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Row(s.art, s.title, listOf(s.artist, s.album).filter { it.isNotEmpty() && it != s.title }.joinToString(" \u00b7 "), playing, onClick, { menu = true }) {
        Text(fmtTime(s.duration), color = TextDim, fontSize = 12.sp)
        IconButton({ menu = true }) { Icon(Icons.Rounded.MoreVert, "More", tint = TextDim) }
    }
    if (menu) SongMenu(m, s, playlist) { menu = false }
}

/** A song found online: a tap plays it, the button only downloads. */
@Composable
fun RemoteRow(m: AppModel, r: Remote, lib: Library, job: Job?, playing: Boolean) {
    val here = r.id in lib.songs
    val sub = buildList {
        add(r.artist)
        if (r.album.isNotEmpty() && r.album != r.title) add(r.album)
        if (r.plays > 0) add(compactCount(r.plays) + if (r.official) " plays" else " views")
    }.joinToString(" \u00b7 ")
    var menu by remember { mutableStateOf(false) }
    Row(lib.songs[r.id]?.art ?: r.cover, r.title, sub, playing, { m.playRemote(r) }, { menu = true }) {
        if (r.duration > 0) Text(fmtTime(r.duration), color = TextDim, fontSize = 12.sp)
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            when {
                here -> Icon(Icons.Rounded.CheckCircle, "In your library", tint = Good)
                job == null -> IconButton({ m.app.downloads.enqueue(listOf(r)) }) { Icon(Icons.Rounded.Download, "Download", tint = TextMain) }
                job.state == JobState.Failed -> IconButton({ m.app.downloads.retry(r.id) }) { Icon(Icons.Rounded.Refresh, "Retry", tint = Danger) }
                else -> Progress(job, Modifier.clickable { m.app.downloads.cancel(r.id) })
            }
        }
    }
    DropdownMenu(menu, { menu = false }) {
        DropdownMenuItem({ Text("Go to ${r.artist.substringBefore(", ")}") }, { menu = false; m.open(Screen.ArtistOf(r.artist.substringBefore(", "))) })
        val s = lib.songs[r.id]
        if (s != null) DropdownMenuItem({ Text("Play next") }, { menu = false; m.player.playNext(listOf(s.id)) })
    }
}

@Composable
fun Progress(job: Job, modifier: Modifier = Modifier) {
    Box(modifier.size(40.dp), contentAlignment = Alignment.Center) {
        if (job.state == JobState.Running && job.progress > 0f) CircularProgressIndicator({ job.progress }, Modifier.size(28.dp), strokeWidth = 3.dp, trackColor = CardHi)
        else CircularProgressIndicator(Modifier.size(28.dp), strokeWidth = 3.dp, trackColor = CardHi, color = if (job.state == JobState.Preparing || job.state == JobState.Running) MaterialTheme.colorScheme.primary else TextDim)
        Icon(Icons.Rounded.Close, "Cancel", Modifier.size(14.dp), tint = TextDim)
    }
}

@Composable
private fun Item(icon: ImageVector, text: String, color: Color = TextMain, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 24.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, tint = if (color == TextMain) TextDim else color)
        Spacer(Modifier.width(20.dp))
        Text(text, color = color, fontSize = 16.sp)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SongMenu(m: AppModel, s: Song, playlist: String? = null, close: () -> Unit) {
    val lib by m.store.library.collectAsState()
    var page by remember { mutableStateOf("main") }
    val context = LocalContext.current
    when (page) {
        "edit" -> return EditSong(m, s, close)
        "delete" -> return AlertDialog(
            close, { TextButton({ m.delete(s); close() }) { Text("Delete", color = Danger) } },
            dismissButton = { TextButton(close) { Text("Cancel") } },
            title = { Text("Delete \"${s.title}\"?") }, text = { Text("The song is removed from this phone.") },
        )
        "new" -> return NameDialog("New playlist", "", close) { m.store.createPlaylist(it, listOf(s.id)); m.say("Added to \"$it\"") }
    }
    ModalBottomSheet(close, containerColor = Panel, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp)) {
            Row(Modifier.padding(horizontal = 24.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Cover(s.art, 48.dp)
                Column(Modifier.padding(start = 12.dp)) {
                    Text(s.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Bold)
                    Text(s.artist, maxLines = 1, overflow = TextOverflow.Ellipsis, color = TextDim, fontSize = 13.sp)
                }
            }
            HorizontalDivider(Modifier.padding(vertical = 8.dp))
            if (page == "add") {
                Item(Icons.Rounded.Add, "New playlist") { page = "new" }
                lib.playlists.forEach { p ->
                    Item(Icons.AutoMirrored.Rounded.QueueMusic, p.name) {
                        m.store.changePlaylist(p.id) { if (s.id in it.songs) it else it.copy(songs = it.songs + s.id) }
                        m.say("Added to \"${p.name}\"")
                        close()
                    }
                }
            } else {
                val liked = s.id in lib.liked
                Item(if (liked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder, if (liked) "Remove from Liked Songs" else "Like") { m.store.toggleLike(s.id); close() }
                Item(Icons.Rounded.SkipNext, "Play next") { m.player.playNext(listOf(s.id)); m.say("Plays next"); close() }
                Item(Icons.AutoMirrored.Rounded.QueueMusic, "Add to queue") { m.player.enqueue(listOf(s.id)); m.say("Added to the queue"); close() }
                Item(Icons.AutoMirrored.Rounded.PlaylistAdd, "Add to playlist") { page = "add" }
                if (playlist != null) Item(Icons.Rounded.RemoveCircleOutline, "Remove from this playlist") { m.store.changePlaylist(playlist) { it.copy(songs = it.songs - s.id) }; close() }
                Item(Icons.Rounded.Person, "Go to artist") { close(); m.open(Screen.ArtistOf(s.artist.substringBefore(", "))) }
                if (s.videoId != null) Item(Icons.Rounded.Share, "Share link") {
                    val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, "https://youtu.be/${s.videoId}")
                    context.startActivity(android.content.Intent.createChooser(send, null))
                    close()
                }
                Item(Icons.Rounded.Edit, "Edit title and artist") { page = "edit" }
                Item(Icons.Rounded.Delete, "Delete from phone", Danger) { page = "delete" }
            }
        }
    }
}

@Composable
fun NameDialog(title: String, initial: String, close: () -> Unit, done: (String) -> Unit) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        close, { TextButton({ done(name.trim()); close() }, enabled = name.isNotBlank()) { Text("Save") } },
        dismissButton = { TextButton(close) { Text("Cancel") } },
        title = { Text(title) }, text = { OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("Name") }) },
    )
}

@Composable
private fun EditSong(m: AppModel, s: Song, close: () -> Unit) {
    var title by remember { mutableStateOf(s.title) }
    var artist by remember { mutableStateOf(s.artist) }
    AlertDialog(
        close,
        {
            TextButton({
                val new = s.copy(title = title.trim(), artist = artist.trim())
                m.store.updateSong(s.id) { it.copy(title = new.title, artist = new.artist) }
                if (new != s) m.loadLyrics(new, force = true)
                close()
            }, enabled = title.isNotBlank() && artist.isNotBlank()) { Text("Save") }
        },
        dismissButton = { TextButton(close) { Text("Cancel") } },
        title = { Text("Edit song") },
        text = {
            Column {
                OutlinedTextField(title, { title = it }, singleLine = true, label = { Text("Title") })
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(artist, { artist = it }, singleLine = true, label = { Text("Artist") })
            }
        },
    )
}

/** Big play button with shuffle next to it. */
@Composable
fun PlayRow(enabled: Boolean, onPlay: () -> Unit, onShuffle: () -> Unit, more: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Button(onPlay, enabled = enabled) { Icon(Icons.Rounded.PlayArrow, null); Spacer(Modifier.width(6.dp)); Text("Play") }
        Spacer(Modifier.width(8.dp))
        FilledTonalButton(onShuffle, enabled = enabled, colors = ButtonDefaults.filledTonalButtonColors(containerColor = CardHi)) {
            Icon(Icons.Rounded.Shuffle, null, Modifier.size(18.dp)); Spacer(Modifier.width(6.dp)); Text("Shuffle")
        }
        Spacer(Modifier.weight(1f))
        more()
    }
}

@Composable
fun ArtistCard(a: String, image: String?, onClick: () -> Unit) {
    Column(Modifier.width(116.dp).clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick).padding(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Cover(image, 100.dp, shape = CircleShape)
        Text(a, Modifier.padding(top = 8.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 14.sp)
    }
}
