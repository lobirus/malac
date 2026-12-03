package io.malac.app.ui.workspaces

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.malac.app.R
import io.malac.app.ui.components.StartButton
import io.malac.app.ui.theme.malac
import io.malac.core.format.baseName
import io.malac.core.format.displayPath
import io.malac.core.net.DaemonApi
import io.malac.core.net.DaemonException
import io.malac.core.protocol.FolderListing
import io.malac.core.state.DaemonState
import kotlinx.coroutines.launch

/** A screen with a button that starts something in a folder the user picks. */
@Composable
fun StartInFolder(
    api: DaemonApi,
    state: DaemonState,
    label: String,
    enabled: Boolean,
    onPick: (folder: String) -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    var picking by rememberSaveable { mutableStateOf(false) }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize(), content = content)
        if (enabled) StartButton(label, onClick = { picking = true }, Modifier.align(Alignment.BottomEnd))
    }
    if (picking) {
        FolderSheet(
            api = api,
            title = label,
            recent = state.recentFolders(),
            home = state.daemon?.userHome,
            onPick = { picking = false; onPick(it) },
            onDismiss = { picking = false },
        )
    }
}

/** Picks a folder on the daemon's machine: a recent one, or by browsing. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FolderSheet(
    api: DaemonApi,
    title: String,
    recent: List<String>,
    home: String?,
    onPick: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    var listing by remember { mutableStateOf<FolderListing?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    suspend fun load(path: String?) {
        try {
            listing = api.folders(path)
            error = null
        } catch (failure: DaemonException) {
            error = failure.message
        }
    }
    LaunchedEffect(api) { load(null) }

    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        val here = listing
        Row(Modifier.padding(horizontal = 4.dp).heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
            if (here?.parent != null) {
                IconButton(onClick = { scope.launch { load(here.parent) } }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = stringResource(R.string.parent_folder))
                }
            }
            Column(Modifier.padding(horizontal = 12.dp)) {
                Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
                if (here != null) FolderPath(displayPath(here.path, home))
            }
        }
        error?.let {
            Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.malac.red, modifier = Modifier.padding(16.dp))
        }
        LazyColumn(Modifier.weight(1f)) {
            if (here == null) return@LazyColumn
            if (here.parent == null && recent.isNotEmpty()) {
                item { SectionLabel(stringResource(R.string.recent_folders)) }
                items(recent) { path -> FolderRow(baseName(path), displayPath(path, home), onClick = { onPick(path) }) }
                item { SectionLabel(stringResource(R.string.browse_folders)) }
            }
            items(here.entries, key = { it.path }) { entry ->
                FolderRow(entry.name, onClick = { scope.launch { load(entry.path) } })
            }
            if (here.entries.isEmpty()) {
                item { Text(stringResource(R.string.no_folders), color = MaterialTheme.malac.text2, modifier = Modifier.padding(16.dp)) }
            }
        }
        if (here != null) {
            Button(onClick = { onPick(here.path) }, modifier = Modifier.fillMaxWidth().padding(16.dp)) {
                Text(stringResource(R.string.open_named, baseName(here.path)), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

@Composable
private fun SectionLabel(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.malac.text2,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp).semantics { heading() },
    )
}

@Composable
private fun FolderPath(path: String) {
    Text(
        path,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.malac.text2,
        maxLines = 1,
        overflow = TextOverflow.StartEllipsis,
    )
}

/** A folder to pick, with its [path], or without one to go into. */
@Composable
private fun FolderRow(name: String, path: String? = null, onClick: () -> Unit) {
    Column(Modifier.clickable(role = Role.Button, onClick = onClick)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (path != null) FolderPath(path)
            }
            if (path == null) {
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null, tint = MaterialTheme.malac.text3)
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, modifier = Modifier.padding(start = 16.dp))
    }
}
