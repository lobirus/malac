package io.malac.app.ui.agent

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.malac.app.R
import io.malac.app.ui.theme.malac
import io.malac.core.net.DaemonApi
import io.malac.core.net.DaemonException
import io.malac.core.protocol.ConversationPoint
import io.malac.core.protocol.ConversationTree
import io.malac.core.protocol.PointKind

/** What picking a point of a conversation does. */
enum class Branch {
    /** Goes back to before a prompt. */
    Rewind,

    /** Continues from the point in a new tab. */
    Fork,
}

/** The daemon refuses to rewind an agent that is [running]. */
@Composable
fun ConversationMenu(running: Boolean, onPick: (Branch) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) {
            Icon(Icons.Filled.MoreVert, contentDescription = stringResource(R.string.conversation_actions))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.rewind)) },
                enabled = !running,
                onClick = { open = false; onPick(Branch.Rewind) },
            )
            DropdownMenuItem(text = { Text(stringResource(R.string.fork)) }, onClick = { open = false; onPick(Branch.Fork) })
        }
    }
}

/** The points of the branch in use that [branch] can go to, latest first. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BranchSheet(branch: Branch, agentId: String, api: DaemonApi, onPick: (ConversationPoint) -> Unit, onDismiss: () -> Unit) {
    val loaded by produceState<Result<ConversationTree>?>(null, agentId) {
        value = try {
            Result.success(api.tree(agentId))
        } catch (error: DaemonException) {
            Result.failure(error)
        }
    }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp)) {
            Text(
                stringResource(if (branch == Branch.Rewind) R.string.rewind else R.string.fork),
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                stringResource(if (branch == Branch.Rewind) R.string.rewind_detail else R.string.fork_detail),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.malac.text2,
            )
        }
        val tree = loaded?.getOrNull()
        val error = loaded?.exceptionOrNull()
        val points = tree?.let { if (branch == Branch.Rewind) it.rewindPoints else it.forkPoints }.orEmpty()
        when {
            error != null -> SheetNote(stringResource(R.string.points_failed, error.message.orEmpty()))
            tree == null -> CircularProgressIndicator(Modifier.padding(16.dp))
            points.isEmpty() -> SheetNote(stringResource(R.string.no_points))
            else -> LazyColumn {
                items(points.asReversed(), key = { it.entry }) { PointRow(it, onClick = { onPick(it) }) }
            }
        }
    }
}

@Composable
private fun SheetNote(text: String) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.malac.text2, modifier = Modifier.padding(16.dp))
}

@Composable
private fun PointRow(point: ConversationPoint, onClick: () -> Unit) {
    val kind = stringResource(
        when (point.kind) {
            PointKind.Prompt -> R.string.you
            PointKind.Answer -> R.string.point_answer
            PointKind.Stopped -> R.string.phase_stopped
            PointKind.Compaction -> R.string.compacted
        },
    )
    Column(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick)) {
        Column(Modifier.heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 10.dp)) {
            Text(kind, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.malac.text2)
            if (point.text.isNotBlank()) {
                Text(point.text.trim(), style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant, modifier = Modifier.padding(start = 16.dp))
    }
}
