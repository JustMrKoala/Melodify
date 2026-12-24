package com.justmrkoala.melodify.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.justmrkoala.melodify.BuildConfig
import com.justmrkoala.melodify.core.*
import kotlinx.coroutines.launch
import java.util.Calendar

private fun count(n: Int) = if (n == 1) "1 song" else "$n songs"

/** What most screens need to draw rows. */
class Look(val lib: Library, val jobs: Map<String, Job>, val current: String?)

@Composable
fun BackBar(m: AppModel, title: String, modifier: Modifier = Modifier, actions: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth().statusBarsPadding().padding(horizontal = 4.dp).height(56.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton({ m.back() }) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, "Back") }
        Text(title, Modifier.weight(1f), fontSize = 20.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        actions()
    }
}

private fun LazyListScope.songs(m: AppModel, l: Look, list: List<Song>, playlist: String? = null) {
    val ids = list.map { it.id }
    itemsIndexed(list, key = { _, s -> s.id }) { i, s -> SongRow(m, s, s.id == l.current, playlist) { m.player.play(ids, i) } }
}

@Composable
fun HomeScreen(m: AppModel, l: Look) {
    val all = l.lib.songs.values
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
        item {
            val h = Calendar.getInstance().get(Calendar.HOUR_OF_DAY)
            Row(Modifier.statusBarsPadding().padding(start = 16.dp, end = 4.dp, top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(if (h in 5..11) "Good morning" else if (h in 12..17) "Good afternoon" else "Good evening", Modifier.weight(1f), fontSize = 26.sp, fontWeight = FontWeight.Bold)
                val n = l.jobs.values.count { it.state.active }
                IconButton({ m.open(Screen.Downloads) }) {
                    BadgedBox({ if (n > 0) Badge(containerColor = MaterialTheme.colorScheme.primary) { Text("$n") } }) { Icon(Icons.Rounded.Download, "Downloads") }
                }
                IconButton({ m.open(Screen.Settings) }) { Icon(Icons.Rounded.Settings, "Settings") }
            }
        }
        if (all.isEmpty()) {
            item { Hint(Icons.Rounded.LibraryMusic, "Your library is empty", "Search for a song or a band. You can also bring over the library of Melodify on your PC in Settings.", "Search music") { m.open(Screen.Search) } }
            return@LazyColumn
        }
        val recent = all.filter { it.lastPlayed > 0 }.sortedByDescending { it.lastPlayed }.take(15)
        val new = all.sortedByDescending { it.addedAt }.take(15)
        val top = all.filter { it.playCount > 0 }.sortedByDescending { it.playCount }.take(30)
        item {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Tile("Liked Songs", count(l.lib.existing(l.lib.liked).size), Icons.Rounded.Favorite, listOf(Violet, Pink), Modifier.weight(1f)) { m.open(Screen.Liked) }
                Tile("Shuffle all", count(all.size), Icons.Rounded.Shuffle, listOf(Color(0xFF0EA5E9), Violet), Modifier.weight(1f)) {
                    val ids = all.map { it.id }.shuffled()
                    m.player.play(ids, 0, shuffle = true)
                }
            }
        }
        if (recent.isNotEmpty()) carousel(m, "Jump back in", recent)
        carousel(m, "Recently added", new)
        item {
            val artists = all.groupBy { it.artist.substringBefore(", ") }.entries.sortedByDescending { e -> e.value.sumOf { it.playCount } * 10 + e.value.size }.take(15)
            SectionTitle("Your artists")
            LazyRow(contentPadding = PaddingValues(horizontal = 8.dp)) {
                items(artists, key = { it.key }) { (name, songs) -> ArtistCard(name, songs.firstNotNullOfOrNull { it.art }) { m.open(Screen.ArtistOf(name)) } }
            }
        }
        if (top.isNotEmpty()) {
            item { SectionTitle("Your top songs") }
            songs(m, l, top.take(10))
        }
    }
}

@Composable
private fun Tile(title: String, sub: String, icon: androidx.compose.ui.graphics.vector.ImageVector, colors: List<Color>, modifier: Modifier, onClick: () -> Unit) {
    Column(modifier.clip(RoundedCornerShape(14.dp)).background(Brush.linearGradient(colors)).clickable(onClick = onClick).padding(14.dp)) {
        Icon(icon, null, tint = Color.White)
        Spacer(Modifier.height(18.dp))
        Text(title, color = Color.White, fontWeight = FontWeight.Bold)
        Text(sub, color = Color.White.copy(alpha = 0.8f), fontSize = 13.sp)
    }
}

private fun LazyListScope.carousel(m: AppModel, title: String, list: List<Song>) = item {
    SectionTitle(title)
    LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
        itemsIndexed(list, key = { _, s -> s.id }) { i, s ->
            Column(Modifier.width(144.dp).clip(RoundedCornerShape(12.dp)).clickable { m.player.play(list.map { it.id }, i) }.padding(6.dp)) {
                Cover(s.art, 132.dp, shape = RoundedCornerShape(10.dp))
                Text(s.title, Modifier.padding(top = 8.dp), maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Medium, fontSize = 14.sp)
                Text(s.artist, maxLines = 1, overflow = TextOverflow.Ellipsis, color = TextDim, fontSize = 13.sp)
            }
        }
    }
}

private val GENRES = listOf(
    Triple("Top hits", "top hits", 0xFFE91E63), Triple("Hip hop", "hip hop hits", 0xFFFF7043), Triple("Pop", "pop hits", 0xFF7C4DFF),
    Triple("Lo-fi", "lofi beats", 0xFF009688), Triple("Rock", "rock classics", 0xFFC62828), Triple("Dance", "dance hits", 0xFF2979FF),
    Triple("Chill", "chill vibes", 0xFF388E3C), Triple("Throwback", "2000s throwback hits", 0xFFF57C00), Triple("Phonk", "phonk", 0xFF5E35B1), Triple("R&B", "r&b hits", 0xFFAD1457),
)

@Composable
fun SearchScreen(m: AppModel, l: Look) {
    val focus = LocalFocusManager.current
    var tab by rememberSaveable(m.results) { mutableStateOf("All") }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        TextField(
            m.query, { m.query = it }, Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
            placeholder = { Text("Songs, artists or a YouTube link") }, singleLine = true, shape = CircleShape,
            leadingIcon = { Icon(Icons.Rounded.Search, null) },
            trailingIcon = { if (m.query.isNotEmpty()) IconButton({ m.clearSearch() }) { Icon(Icons.Rounded.Close, "Clear") } },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { focus.clearFocus(); m.search() }),
            colors = TextFieldDefaults.colors(focusedContainerColor = Card, unfocusedContainerColor = Card, focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
        )
        when (val r = m.results) {
            null -> Browse(m, l)
            Load.Busy -> Box(Modifier.fillMaxWidth().padding(48.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            is Load.Failed -> Hint(Icons.Rounded.CloudOff, "Search did not work", r.why, "Try again") { m.search() }
            is Load.Ok -> {
                val v = r.value
                val row: @Composable (Remote) -> Unit = { RemoteRow(m, it, l.lib, l.jobs[it.id], it.id == l.current) }
                if (v.playlist == null && (v.videos.isNotEmpty() || v.artists.isNotEmpty())) {
                    Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (t in listOf("All", "Songs", "Videos", "Artists")) FilterChip(tab == t, { tab = t }, { Text(t) })
                    }
                }
                LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
                    if (v.songs.isEmpty() && v.videos.isEmpty() && v.artists.isEmpty()) item { Hint(Icons.Rounded.SearchOff, "Nothing found", "Try other words.") }
                    if (v.playlist != null) item {
                        SectionTitle(v.playlist)
                        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button({ m.app.downloads.enqueue(v.songs) }) { Text("Download all (${v.songs.size})") }
                            FilledTonalButton({
                                m.store.createPlaylist(v.playlist, v.songs.map { it.id })
                                m.app.downloads.enqueue(v.songs)
                                m.say("Saved as playlist \"${v.playlist}\"")
                            }, colors = ButtonDefaults.filledTonalButtonColors(containerColor = CardHi)) { Text("As playlist") }
                        }
                    }
                    // an artist wins when the search is just their name
                    val exact = v.artists.firstOrNull { norm(it.name) == norm(m.query) }
                    if (tab == "All" && exact != null) item {
                        Row(
                            Modifier.padding(16.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Card).clickable { m.open(Screen.ArtistOf(exact.name)) }.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Cover(exact.image, 84.dp, shape = CircleShape)
                            Column(Modifier.padding(start = 16.dp)) {
                                Text(exact.name, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                                Text(listOf("Artist", exact.audience).filter { it.isNotEmpty() }.joinToString(" \u00b7 "), color = TextDim, fontSize = 13.sp)
                            }
                        }
                    }
                    if (v.songs.isNotEmpty() && (tab == "All" || tab == "Songs")) {
                        if (tab == "All" && v.playlist == null) item { SectionTitle("Songs", action = "Show all".takeIf { v.songs.size > 6 }) { tab = "Songs" } }
                        items(if (tab == "All" && v.playlist == null) v.songs.take(6) else v.songs, key = { "s" + it.id }) { row(it) }
                    }
                    if (v.artists.isNotEmpty() && tab == "All") item {
                        SectionTitle("Artists")
                        LazyRow(contentPadding = PaddingValues(horizontal = 8.dp)) { items(v.artists.take(8), key = { it.id }) { a -> ArtistCard(a.name, a.image) { m.open(Screen.ArtistOf(a.name)) } } }
                    }
                    if (tab == "Artists") items(v.artists, key = { "a" + it.id }) { a ->
                        Row(Modifier.fillMaxWidth().clickable { m.open(Screen.ArtistOf(a.name)) }.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Cover(a.image, 56.dp, shape = CircleShape)
                            Column(Modifier.padding(start = 14.dp)) { Text(a.name); Text(a.audience, color = TextDim, fontSize = 13.sp) }
                        }
                    }
                    if (v.videos.isNotEmpty() && (tab == "All" || tab == "Videos")) {
                        if (tab == "All") item { SectionTitle("Videos", action = "Show all".takeIf { v.videos.size > 6 }) { tab = "Videos" } }
                        items(if (tab == "All") v.videos.take(6) else v.videos, key = { "v" + it.id }) { row(it) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Browse(m: AppModel, l: Look) = LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
    if (l.lib.recentSearches.isNotEmpty()) {
        item { SectionTitle("Recent searches", action = "Clear") { m.store.update { it.copy(recentSearches = emptyList()) } } }
        items(l.lib.recentSearches, key = { it }) { q ->
            Row(Modifier.fillMaxWidth().clickable { m.openSearch(q) }.padding(horizontal = 16.dp, vertical = 12.dp)) {
                Icon(Icons.Rounded.History, null, tint = TextDim); Text(q, Modifier.padding(start = 14.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
    item { SectionTitle("Browse") }
    items(GENRES.chunked(2)) { pair ->
        Row(Modifier.padding(horizontal = 16.dp, vertical = 5.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            for ((name, q, c) in pair) Box(Modifier.weight(1f).height(84.dp).clip(RoundedCornerShape(12.dp)).background(Color(c)).clickable { m.openSearch(q) }.padding(14.dp)) {
                Text(name, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 17.sp)
            }
        }
    }
}

@Composable
fun LibraryScreen(m: AppModel, l: Look) {
    var tab by rememberSaveable { mutableStateOf("Songs") }
    var sort by rememberSaveable { mutableStateOf("Recently added") }
    var filter by rememberSaveable { mutableStateOf("") }
    var filtering by rememberSaveable { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp, top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Your Library", Modifier.weight(1f), fontSize = 26.sp, fontWeight = FontWeight.Bold)
            IconButton({ filtering = !filtering; filter = ""; tab = "Songs" }) { Icon(Icons.Rounded.Search, "Filter") }
            IconButton({ naming = true }) { Icon(Icons.Rounded.Add, "New playlist") }
        }
        Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (t in listOf("Songs", "Playlists", "Artists")) FilterChip(tab == t, { tab = t }, { Text(t) })
        }
        if (filtering && tab == "Songs") OutlinedTextField(filter, { filter = it }, Modifier.fillMaxWidth().padding(horizontal = 16.dp), singleLine = true, placeholder = { Text("Find in your library") })
        val songs = remember(l.lib.songs, sort, filter) {
            l.lib.songs.values.filter { s -> filter.isBlank() || norm(filter) in norm(s.title + s.artist + s.album) }.let { list ->
                when (sort) {
                    "Title" -> list.sortedBy { it.title.lowercase() }
                    "Artist" -> list.sortedBy { it.artist.lowercase() }
                    "Most played" -> list.sortedByDescending { it.playCount }
                    else -> list.sortedByDescending { it.addedAt }
                }
            }
        }
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            when (tab) {
                "Songs" -> {
                    item {
                        PlayRow(songs.isNotEmpty(), { m.player.play(songs.map { it.id }, shuffle = false) }, { m.player.play(songs.map { it.id }.shuffled(), shuffle = true) }) {
                            var open by remember { mutableStateOf(false) }
                            Box {
                                TextButton({ open = true }) { Icon(Icons.Rounded.SwapVert, null, tint = TextDim); Text(sort, color = TextDim, fontSize = 13.sp) }
                                DropdownMenu(open, { open = false }) { for (o in listOf("Recently added", "Title", "Artist", "Most played")) DropdownMenuItem({ Text(o) }, { sort = o; open = false }) }
                            }
                        }
                    }
                    if (songs.isEmpty()) item { Hint(Icons.Rounded.LibraryMusic, if (filter.isBlank()) "No songs yet" else "Nothing found", if (filter.isBlank()) "Songs you download appear here." else "No song matches \"$filter\".") }
                    songs(m, l, songs)
                }
                "Playlists" -> {
                    item { ListItem("Liked Songs", count(l.lib.existing(l.lib.liked).size), { Box(Modifier.size(56.dp).clip(RoundedCornerShape(8.dp)).background(Brush.linearGradient(listOf(Violet, Pink))), Alignment.Center) { Icon(Icons.Rounded.Favorite, null, tint = Color.White) } }) { m.open(Screen.Liked) } }
                    items(l.lib.playlists, key = { it.id }) { p ->
                        val s = l.lib.existing(p.songs)
                        ListItem(p.name, count(s.size), { Cover(s.firstNotNullOfOrNull { it.art }, 56.dp) }) { m.open(Screen.PlaylistOf(p.id)) }
                    }
                    item { ListItem("New playlist", "", { Box(Modifier.size(56.dp).clip(RoundedCornerShape(8.dp)).background(Card), Alignment.Center) { Icon(Icons.Rounded.Add, null) } }) { naming = true } }
                }
                "Artists" -> items(l.lib.songs.values.groupBy { it.artist.substringBefore(", ") }.toSortedMap(String.CASE_INSENSITIVE_ORDER).entries.toList(), key = { it.key }) { (name, s) ->
                    ListItem(name, count(s.size), { Cover(s.firstNotNullOfOrNull { it.art }, 56.dp, shape = CircleShape) }) { m.open(Screen.ArtistOf(name)) }
                }
            }
        }
    }
    if (naming) NameDialog("New playlist", "", { naming = false }) { m.open(Screen.PlaylistOf(m.store.createPlaylist(it))) }
}

@Composable
private fun ListItem(title: String, sub: String, lead: @Composable () -> Unit, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
        lead()
        Column(Modifier.padding(start = 14.dp)) {
            Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 16.sp)
            if (sub.isNotEmpty()) Text(sub, color = TextDim, fontSize = 13.sp)
        }
    }
}

@Composable
private fun Header(cover: String?, round: Boolean, title: String, sub: String, color: Int?) {
    Column(
        Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color(color ?: 0xFF2A2350.toInt()).copy(alpha = 0.8f), Bg))).statusBarsPadding().padding(top = 44.dp, bottom = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Cover(cover, 168.dp, shape = if (round) CircleShape else RoundedCornerShape(14.dp))
        Text(title, Modifier.padding(start = 24.dp, end = 24.dp, top = 14.dp), fontSize = 26.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        Text(sub, color = TextDim, fontSize = 14.sp)
    }
}

@Composable
fun CollectionScreen(m: AppModel, l: Look, playlist: Playlist?) {
    val songs = l.lib.existing(playlist?.songs ?: l.lib.liked)
    val ids = songs.map { it.id }
    var menu by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf("") }
    Box {
        BackBar(m, "", Modifier.zIndex(1f)) {
            if (playlist != null) Box {
                IconButton({ menu = true }) { Icon(Icons.Rounded.MoreVert, "More") }
                DropdownMenu(menu, { menu = false }) {
                    DropdownMenuItem({ Text("Rename") }, { menu = false; dialog = "rename" })
                    DropdownMenuItem({ Text("Delete playlist", color = Danger) }, { menu = false; dialog = "delete" })
                }
            }
        }
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            item { Header(songs.firstNotNullOfOrNull { it.art }, false, playlist?.name ?: "Liked Songs", "${count(songs.size)} \u00b7 ${fmtTime(songs.sumOf { it.duration })}", songs.firstOrNull()?.color) }
            item { PlayRow(songs.isNotEmpty(), { m.player.play(ids, shuffle = false) }, { m.player.play(ids.shuffled(), shuffle = true) }) }
            if (songs.isEmpty()) item { Hint(Icons.Rounded.MusicNote, "No songs here yet", if (playlist == null) "Tap the heart while a song plays." else "Add songs with the menu next to a song.") }
            songs(m, l, songs, playlist?.id)
        }
    }
    if (playlist != null && dialog == "rename") NameDialog("Rename playlist", playlist.name, { dialog = "" }) { n -> m.store.changePlaylist(playlist.id) { it.copy(name = n) } }
    if (playlist != null && dialog == "delete") AlertDialog(
        { dialog = "" }, { TextButton({ dialog = ""; m.back(); m.store.update { it.copy(playlists = it.playlists.filter { p -> p.id != playlist.id }) } }) { Text("Delete", color = Danger) } },
        dismissButton = { TextButton({ dialog = "" }) { Text("Cancel") } }, title = { Text("Delete \"${playlist.name}\"?") }, text = { Text("The songs stay in your library.") },
    )
}

@Composable
fun ArtistScreen(m: AppModel, l: Look, name: String) {
    LaunchedEffect(name) { m.loadArtist(name) }
    val mine = remember(l.lib.songs, name) { l.lib.byArtist(name) }
    val page = m.artists[norm(name)]
    val online = (page as? Load.Ok)?.value
    Box {
        BackBar(m, "", Modifier.zIndex(1f))
        LazyColumn(contentPadding = PaddingValues(bottom = 24.dp)) {
            item { Header(online?.artist?.image?.ifEmpty { null } ?: mine.firstNotNullOfOrNull { it.art }, true, online?.artist?.name ?: name, online?.artist?.audience.orEmpty(), mine.firstOrNull()?.color) }
            if (mine.isNotEmpty()) {
                val ids = mine.map { it.id }
                item { PlayRow(true, { m.player.play(ids, shuffle = false) }, { m.player.play(ids.shuffled(), shuffle = true) }) }
                item { SectionTitle("In your library") }
                songs(m, l, mine)
            }
            when (page) {
                null, Load.Busy -> item { Box(Modifier.fillMaxWidth().padding(32.dp), Alignment.Center) { CircularProgressIndicator() } }
                is Load.Failed -> item { Hint(Icons.Rounded.CloudOff, "Popular songs did not load", page.why, "Try again") { m.loadArtist(name, retry = true) } }
                is Load.Ok -> {
                    val top = page.value.songs.take(10).filter { it.id !in l.lib.songs }
                    item { SectionTitle("Popular", action = if (top.isEmpty()) null else "Download top ${top.size}") { m.app.downloads.enqueue(top) } }
                    items(page.value.songs, key = { "p" + it.id }) { RemoteRow(m, it, l.lib, l.jobs[it.id], it.id == l.current) }
                }
            }
        }
    }
}

@Composable
fun DownloadsScreen(m: AppModel, l: Look) {
    val jobs = l.jobs.values.toList()
    Column {
        BackBar(m, "Downloads") { if (jobs.isNotEmpty()) TextButton({ m.app.downloads.cancelAll() }) { Text("Clear all", color = TextDim) } }
        if (jobs.isEmpty()) Hint(Icons.Rounded.DownloadDone, "Nothing is downloading", "Finished songs are in your library.")
        LazyColumn {
            items(jobs, key = { it.song.id }) { j ->
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 7.dp, bottom = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                    Cover(j.song.cover, 52.dp)
                    Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                        Text(j.song.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            when (j.state) {
                                JobState.Queued -> "Waiting"
                                JobState.Offline -> "Waiting for a connection"
                                JobState.WaitingForWifi -> "Waiting for Wi-Fi"
                                JobState.Preparing -> "Preparing"
                                JobState.Running -> "${(j.progress * 100).toInt()}%"
                                JobState.Failed -> j.error
                            }, color = if (j.state == JobState.Failed) Danger else TextDim, fontSize = 13.sp, maxLines = 3,
                        )
                    }
                    if (j.state == JobState.Failed) IconButton({ m.app.downloads.retry(j.song.id) }) { Icon(Icons.Rounded.Refresh, "Retry") }
                    IconButton({ m.app.downloads.cancel(j.song.id) }) { if (j.state.active) Progress(j) else Icon(Icons.Rounded.Close, "Remove") }
                }
            }
        }
    }
}

@Composable
fun SettingsScreen(m: AppModel, l: Look) {
    val s = l.lib.settings
    fun set(f: (Settings) -> Settings) = m.store.update { it.copy(settings = f(it.settings)) }
    val scope = rememberCoroutineScope()
    var updating by remember { mutableStateOf(false) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) m.app.scope.launch { m.say("Added ${m.app.downloads.importFiles(uris)} of ${uris.size} files") }
    }
    val desktop = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            m.say(try {
                val n = m.app.downloads.importDesktop(uri)
                if (n == 0) "Everything is already here" else "Downloading $n songs from your PC library"
            } catch (e: Exception) { e.message ?: "Import failed" })
        }
    }
    Column {
        BackBar(m, "Settings")
        LazyColumn(contentPadding = PaddingValues(bottom = 32.dp)) {
            item {
                SectionTitle("Accent colour")
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (a in ACCENTS) Box(Modifier.size(40.dp).clip(CircleShape).background(Color(a)).border(3.dp, if (a == s.accent) Color.White else Color.Transparent, CircleShape).clickable { set { it.copy(accent = a) } })
                }
                SectionTitle("Equalizer")
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (e in EQ_PRESETS.keys) FilterChip(s.eq == e, { set { it.copy(eq = e) } }, { Text(e) })
                }
                SectionTitle("Playback speed")
                Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (v in listOf(0.75f, 1f, 1.25f, 1.5f, 2f)) FilterChip(s.speed == v, { set { it.copy(speed = v) }; m.player.setSpeed(v) }, { Text("${v.toString().removeSuffix(".0")}x") })
                }
                SectionTitle("Downloads")
                Row(Modifier.fillMaxWidth().clickable { set { it.copy(wifiOnly = !it.wifiOnly) } }.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) { Text("Only on Wi-Fi"); Text("Saves your mobile data", color = TextDim, fontSize = 13.sp) }
                    Switch(s.wifiOnly, { v -> set { it.copy(wifiOnly = v) } })
                }
                Action(Icons.Rounded.Update, if (updating) "Updating yt-dlp\u2026" else "Update yt-dlp", "Try this when downloads stop working") {
                    if (!updating) scope.launch { updating = true; m.say(m.app.downloads.updateNow()); updating = false }
                }
                SectionTitle("Bring in music")
                Action(Icons.Rounded.Computer, "Library from your PC", "Copy library.json from the .melodify folder of your PC to this phone and pick it here. Likes and playlists come along, songs are downloaded again.") {
                    desktop.launch(arrayOf("application/json", "application/octet-stream", "text/*"))
                }
                Action(Icons.Rounded.FolderOpen, "Audio files on this phone", "MP3, M4A, FLAC, OGG, WAV") { files.launch(arrayOf("audio/*")) }
                SectionTitle("About")
                Text("Melodify for Android ${BuildConfig.VERSION_NAME}", Modifier.padding(horizontal = 16.dp), color = TextDim)
            }
        }
    }
}

@Composable
private fun Action(icon: androidx.compose.ui.graphics.vector.ImageVector, title: String, sub: String, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null, tint = TextDim)
        Column(Modifier.padding(start = 16.dp)) { Text(title); Text(sub, color = TextDim, fontSize = 13.sp) }
    }
}
