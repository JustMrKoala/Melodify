package com.justmrkoala.melodify.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.Player
import com.justmrkoala.melodify.core.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun AppScreen(m: AppModel) {
    val lib by m.store.library.collectAsStateWithLifecycle()
    val jobs by m.app.downloads.jobs.collectAsStateWithLifecycle()
    val p by m.player.ui.collectAsStateWithLifecycle()
    val look = Look(lib, jobs.associateBy { it.song.id }, p.current)
    val song = lib.songs[p.current]
    val snack = remember { SnackbarHostState() }
    LaunchedEffect(Unit) {
        m.app.downloads.messages.collect {
            snack.currentSnackbarData?.dismiss()
            launch { snack.showSnackbar(it, duration = SnackbarDuration.Short) }
        }
    }
    BackHandler(m.stack.size > 1) { m.back() }
    BackHandler(m.nowPlaying) { m.nowPlaying = false }

    MelodifyTheme(Color(lib.settings.accent)) {
        Surface(Modifier.fillMaxSize(), color = Bg, contentColor = TextMain) {
            Box {
                Scaffold(
                    containerColor = Bg, contentWindowInsets = WindowInsets(0),
                    snackbarHost = { SnackbarHost(snack) },
                    bottomBar = {
                        Column(Modifier.background(Panel)) {
                            if (song != null) MiniPlayer(m, song, p.playing)
                            NavigationBar(containerColor = Panel, tonalElevation = 0.dp) {
                                val root = m.stack.lastOrNull { it is Screen.Home || it is Screen.Search || it is Screen.Library }
                                for ((s, icon, label) in listOf(Triple(Screen.Home, Icons.Rounded.Home, "Home"), Triple(Screen.Search, Icons.Rounded.Search, "Search"), Triple(Screen.Library, Icons.Rounded.LibraryMusic, "Library"))) {
                                    NavigationBarItem(root == s, { m.open(s) }, { Icon(icon, null) }, label = { Text(label) })
                                }
                            }
                        }
                    },
                ) { pad ->
                    val holder = rememberSaveableStateHolder()
                    val top = m.stack.last()
                    Box(Modifier.padding(pad).consumeWindowInsets(pad).imePadding()) {
                        holder.SaveableStateProvider(top.toString()) {
                            when (top) {
                                Screen.Home -> HomeScreen(m, look)
                                Screen.Search -> SearchScreen(m, look)
                                Screen.Library -> LibraryScreen(m, look)
                                Screen.Liked -> CollectionScreen(m, look, null)
                                Screen.Downloads -> DownloadsScreen(m, look)
                                Screen.Settings -> SettingsScreen(m, look)
                                is Screen.ArtistOf -> ArtistScreen(m, look, top.name)
                                is Screen.PlaylistOf -> lib.playlists.find { it.id == top.id }?.let { CollectionScreen(m, look, it) }
                            }
                        }
                    }
                }
                AnimatedVisibility(m.nowPlaying && song != null, enter = slideInVertically { it }, exit = slideOutVertically { it }) {
                    if (song != null) NowPlaying(m, look, song, p)
                }
            }
        }
    }
}

/** Playback position in seconds, refreshed while the screen is visible. */
@Composable
private fun position(m: AppModel, playing: Boolean, every: Long): State<Double> = produceState(m.player.position(), playing, m.player.ui.value.current) {
    while (true) {
        value = m.player.position()
        delay(every)
    }
}

@Composable
private fun MiniPlayer(m: AppModel, s: Song, playing: Boolean) {
    val pos by position(m, playing, 500)
    Column(
        Modifier.padding(horizontal = 8.dp, vertical = 6.dp).clip(RoundedCornerShape(12.dp)).background(Color(s.color ?: 0xFF24242E.toInt()).copy(alpha = 0.55f))
            .clickable { m.nowPlaying = true }
            .pointerInput(Unit) { detectVerticalDragGestures { _, dy -> if (dy < -12) m.nowPlaying = true } },
    ) {
        Row(Modifier.padding(start = 8.dp, top = 6.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(s.art, 42.dp)
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Text(s.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Medium, fontSize = 14.sp)
                Text(s.artist, maxLines = 1, overflow = TextOverflow.Ellipsis, color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp)
            }
            IconButton({ m.player.toggle() }) { Icon(if (playing) Icons.Rounded.Pause else Icons.Rounded.PlayArrow, if (playing) "Pause" else "Play") }
            IconButton({ m.player.next() }) { Icon(Icons.Rounded.SkipNext, "Next") }
        }
        val f = if (s.duration > 0) (pos / s.duration).toFloat().coerceIn(0f, 1f) else 0f
        Box(Modifier.fillMaxWidth().height(2.dp).background(Color.White.copy(alpha = 0.15f))) { Box(Modifier.fillMaxWidth(f).height(2.dp).background(Color.White)) }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NowPlaying(m: AppModel, l: Look, s: Song, p: PlayerUi) {
    var tab by rememberSaveable { mutableStateOf("Song") }
    var menu by remember { mutableStateOf(false) }
    var sleepMenu by remember { mutableStateOf(false) }
    val sleep by sleepTimer.collectAsState()
    LaunchedEffect(s.id) { m.loadLyrics(s) }
    // a lighter accent stays readable on every cover colour
    val accent = androidx.compose.ui.graphics.lerp(MaterialTheme.colorScheme.primary, Color.White, 0.35f)
    Column(
        Modifier.fillMaxSize().background(Bg).background(Brush.verticalGradient(listOf(Color(s.color ?: 0xFF3A2F6B.toInt()), Color(s.color ?: 0xFF3A2F6B.toInt()).copy(alpha = 0.35f), Bg)))
            .clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) {}
            .systemBarsPadding(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 4.dp).pointerInput(Unit) { detectVerticalDragGestures { _, dy -> if (dy > 14) m.nowPlaying = false } },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton({ m.nowPlaying = false }) { Icon(Icons.Rounded.KeyboardArrowDown, "Close") }
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.Center) {
                for (t in listOf("Song", "Lyrics", "Queue")) TextButton({ tab = t }) { Text(t, color = if (t == tab) Color.White else Color.White.copy(alpha = 0.55f), fontWeight = if (t == tab) FontWeight.Bold else FontWeight.Normal) }
            }
            IconButton({ menu = true }) { Icon(Icons.Rounded.MoreVert, "More") }
        }
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            when (tab) {
                "Song" -> Cover(
                    s.art, null,
                    Modifier.padding(horizontal = 28.dp, vertical = 12.dp).aspectRatio(1f, matchHeightConstraintsFirst = false).sizeIn(maxWidth = 460.dp)
                        .pointerInput(Unit) { detectVerticalDragGestures { _, dy -> if (dy > 14) m.nowPlaying = false } },
                    RoundedCornerShape(18.dp),
                )
                "Lyrics" -> LyricsView(m, s, p.playing)
                "Queue" -> QueueView(m, l, p)
            }
        }
        Column(Modifier.widthIn(max = 560.dp).padding(horizontal = 24.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(s.title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                    Text(s.artist, Modifier.clickable { m.open(Screen.ArtistOf(s.artist.substringBefore(", "))) }, maxLines = 1, overflow = TextOverflow.Ellipsis, color = Color.White.copy(alpha = 0.7f))
                }
                val liked = s.id in l.lib.liked
                val size by animateFloatAsState(if (liked) 1.15f else 1f, label = "like")
                IconButton({ m.store.toggleLike(s.id) }) {
                    Icon(if (liked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder, if (liked) "Unlike" else "Like", Modifier.graphicsLayer { scaleX = size; scaleY = size }, tint = if (liked) Pink else Color.White)
                }
            }
            val pos by position(m, p.playing, 250)
            var drag by remember { mutableStateOf<Float?>(null) }
            val dur = m.player.duration().takeIf { it > 0 } ?: s.duration
            Slider(
                drag ?: if (dur > 0) (pos / dur).toFloat().coerceIn(0f, 1f) else 0f, { drag = it }, Modifier.fillMaxWidth(),
                onValueChangeFinished = { drag?.let { m.player.seek(it * dur) }; drag = null },
                colors = SliderDefaults.colors(thumbColor = Color.White, activeTrackColor = Color.White, inactiveTrackColor = Color.White.copy(alpha = 0.25f)),
                thumb = { Box(Modifier.size(20.dp), Alignment.Center) { Box(Modifier.size(14.dp).clip(CircleShape).background(Color.White)) } },
                track = { st -> SliderDefaults.Track(st, Modifier.height(4.dp), thumbTrackGapSize = 0.dp, drawStopIndicator = null, colors = SliderDefaults.colors(activeTrackColor = Color.White, inactiveTrackColor = Color.White.copy(alpha = 0.25f))) },
            )
            Row {
                Text(fmtTime(drag?.let { it * dur } ?: pos), Modifier.weight(1f), fontSize = 12.sp, color = Color.White.copy(alpha = 0.7f))
                Text(fmtTime(dur), fontSize = 12.sp, color = Color.White.copy(alpha = 0.7f))
            }
            Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                val shuffle = l.lib.session.shuffle
                Tool(Icons.Rounded.Shuffle, "Shuffle", if (shuffle) accent else Color.White) { m.player.toggleShuffle() }
                IconButton({ m.player.previous() }, Modifier.size(56.dp)) { Icon(Icons.Rounded.SkipPrevious, "Previous", Modifier.size(40.dp)) }
                Box(Modifier.size(70.dp).clip(CircleShape).background(Color.White).clickable { m.player.toggle() }, Alignment.Center) {
                    Icon(if (p.playing) Icons.Rounded.Pause else Icons.Rounded.PlayArrow, if (p.playing) "Pause" else "Play", Modifier.size(40.dp), tint = Color.Black)
                }
                IconButton({ m.player.next() }, Modifier.size(56.dp)) { Icon(Icons.Rounded.SkipNext, "Next", Modifier.size(40.dp)) }
                Tool(if (p.repeat == Player.REPEAT_MODE_ONE) Icons.Rounded.RepeatOne else Icons.Rounded.Repeat, "Repeat", if (p.repeat != Player.REPEAT_MODE_OFF) accent else Color.White) { m.player.cycleRepeat() }
            }
            Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                Tool(Icons.Rounded.Lyrics, "Lyrics", if (tab == "Lyrics") accent else Color.White) { tab = if (tab == "Lyrics") "Song" else "Lyrics" }
                Box {
                    Tool(Icons.Rounded.Bedtime, "Sleep timer", if (sleep != null) accent else Color.White) { sleepMenu = true }
                    DropdownMenu(sleepMenu, { sleepMenu = false }) {
                        fun set(v: Sleep?) { sleepTimer.value = v; sleepMenu = false }
                        sleep?.let { DropdownMenuItem({ Text("Turn off (${if (it.endOfSong) "end of song" else "${(it.at - System.currentTimeMillis()) / 60000 + 1} min left"})") }, { set(null) }) }
                        for (min in listOf(10, 20, 30, 45, 60)) DropdownMenuItem({ Text("$min minutes") }, { set(Sleep(System.currentTimeMillis() + min * 60000L)) })
                        DropdownMenuItem({ Text("End of this song") }, { set(Sleep(endOfSong = true)) })
                    }
                }
                Tool(Icons.AutoMirrored.Rounded.QueueMusic, "Queue", if (tab == "Queue") accent else Color.White) { tab = if (tab == "Queue") "Song" else "Queue" }
            }
        }
    }
    if (menu) SongMenu(m, s) { menu = false }
}

@Composable
private fun Tool(icon: ImageVector, name: String, tint: Color, onClick: () -> Unit) = IconButton(onClick) { Icon(icon, name, tint = tint) }

@Composable
private fun LyricsView(m: AppModel, s: Song, playing: Boolean) {
    when (val state = m.lyrics[s.id]) {
        null, Load.Busy -> CircularProgressIndicator(color = Color.White)
        is Load.Failed -> Hint(Icons.Rounded.CloudOff, "Lyrics did not load", state.why, "Try again") { m.loadLyrics(s, force = true) }
        is Load.Ok -> {
            val l = state.value
            when {
                l.synced.isNotEmpty() -> Synced(m, s, l, playing)
                l.plain.isNotBlank() -> Text(l.plain, Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp), fontSize = 18.sp, lineHeight = 28.sp)
                l.instrumental -> Hint(Icons.Rounded.MusicNote, "Instrumental", "This song has no words.")
                else -> Hint(Icons.Rounded.Lyrics, "No lyrics found", "Check the title and artist with \"Edit title and artist\".", "Search again") { m.loadLyrics(s, force = true) }
            }
        }
    }
}

@Composable
private fun Synced(m: AppModel, s: Song, l: Lyrics, playing: Boolean) {
    val pos by position(m, playing, 100)
    val line by remember(l) { derivedStateOf { l.lineAt(pos - s.lyricsOffset + 0.15) } }
    val list = rememberLazyListState()
    val dragged by list.interactionSource.collectIsDraggedAsState()
    var touchedAt by remember { mutableLongStateOf(0L) }
    LaunchedEffect(dragged) { if (dragged) touchedAt = System.currentTimeMillis() }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val third = with(androidx.compose.ui.platform.LocalDensity.current) { (maxHeight / 3).roundToPx() }
        LaunchedEffect(line) {
            // scrolling by hand gets a few seconds of peace
            if (line >= 0 && !dragged && System.currentTimeMillis() - touchedAt > 4000) list.animateScrollToItem(line, -third)
        }
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(horizontal = 24.dp, vertical = 24.dp)) {
            itemsIndexed(l.synced) { i, x ->
                val a by animateFloatAsState(if (i == line) 1f else if (i < line) 0.35f else 0.5f, label = "line")
                Text(
                    x.text.ifEmpty { "\u266A" },
                    Modifier.fillMaxWidth().clickable { touchedAt = 0; m.player.seek(x.at + s.lyricsOffset) }.padding(vertical = 8.dp).graphicsLayer { alpha = a },
                    fontSize = 24.sp, lineHeight = 31.sp, fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

@Composable
private fun QueueView(m: AppModel, l: Look, p: PlayerUi) {
    val list = rememberLazyListState(p.index.coerceAtLeast(0))
    LazyColumn(Modifier.fillMaxSize(), list) {
        itemsIndexed(p.queue) { i, id ->
            val s = l.lib.songs[id] ?: return@itemsIndexed
            Row(
                Modifier.fillMaxWidth().clickable { m.player.jump(i) }.background(if (i == p.index) Color.White.copy(alpha = 0.12f) else Color.Transparent).padding(start = 20.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Cover(s.art, 44.dp)
                Column(Modifier.weight(1f).padding(horizontal = 12.dp).graphicsLayer { alpha = if (i < p.index) 0.5f else 1f }) {
                    Text(s.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(s.artist, maxLines = 1, overflow = TextOverflow.Ellipsis, color = Color.White.copy(alpha = 0.65f), fontSize = 13.sp)
                }
                if (i != p.index) IconButton({ m.player.removeAt(i) }) { Icon(Icons.Rounded.Close, "Remove from queue", tint = Color.White.copy(alpha = 0.6f)) }
            }
        }
    }
}
