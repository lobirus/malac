package io.malac.app.ui.agent

import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.malac.app.R
import io.malac.app.connection.ActiveDaemon
import io.malac.app.files.SharedFileStore
import io.malac.app.ui.Commands
import io.malac.app.ui.components.ConnectionBanner
import io.malac.app.ui.components.EmptyState
import io.malac.app.ui.components.MicrophoneAccessDialogs
import io.malac.app.ui.components.ScreenTopBar
import io.malac.app.ui.components.rememberMicrophoneAccess
import io.malac.app.ui.label
import io.malac.core.format.firstLine
import io.malac.core.format.truncate
import io.malac.core.net.DaemonConnection
import io.malac.core.protocol.Command
import io.malac.core.protocol.ServerMessage
import io.malac.core.state.DaemonState
import io.malac.core.state.Phase
import io.malac.core.transcript.TranscriptItem
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.launch

/**
 * An agent's transcript with its composer, or with [agentId] null a
 * composer that starts a new agent in [newInTab]. [onTalk] opens talk mode
 * in the agent's tab.
 */
@Composable
fun AgentScreen(
    active: ActiveDaemon,
    commands: Commands,
    agentId: String?,
    newInTab: String?,
    status: DaemonConnection.Status,
    onOpenAgent: (String) -> Unit,
    onStarted: (String) -> Unit,
    onTalk: (tab: String, agent: String?) -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val viewModel = viewModel(key = agentId ?: "new:$newInTab") { AgentViewModel(context, active, agentId) }
    val state by active.connection.state.collectAsStateWithLifecycle()
    val transcript by viewModel.transcript.collectAsStateWithLifecycle()
    val agent = agentId?.let { state.agents[it] }
    val tab = agent?.let { state.tabOf(it.id) } ?: state.tab(newInTab)
    val phase = agent?.let { state.phase(it) }
    val running = phase == Phase.Running || phase == Phase.AwaitingApproval
    val online = status == DaemonConnection.Status.Online
    val microphone = rememberMicrophoneAccess()
    MicrophoneAccessDialogs(microphone)
    var branch by remember { mutableStateOf<Branch?>(null) }

    Column(Modifier.fillMaxSize()) {
        ScreenTopBar(
            title = agent?.displayName ?: stringResource(R.string.new_agent),
            subtitle = listOfNotNull(phase?.label(), agent?.model?.ifEmpty { null }, tab?.name).joinToString(" · "),
            onBack = onBack,
            actions = {
                if (online && tab != null && state.voice?.talk?.ready == true) {
                    IconButton(onClick = { microphone.request { onTalk(tab.id, agentId) } }) {
                        Icon(painterResource(R.drawable.ic_headset), contentDescription = stringResource(R.string.talk_mode))
                    }
                }
                if (online && agentId != null && agent?.isTopLevel != false) {
                    ConversationMenu(running, onPick = { branch = it })
                }
            },
        )
        ConnectionBanner(status, state.shutdownReason, active.connection::reconnectNow)
        Box(Modifier.weight(1f)) {
            when {
                agentId == null -> EmptyState(stringResource(R.string.new_agent_hint, tab?.name.orEmpty()))
                transcript.loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                transcript.items.isEmpty() && transcript.draft == null -> EmptyState(
                    agent?.displayName.orEmpty(),
                    stringResource(if (agent?.live == true) R.string.waiting_first_message else R.string.no_messages),
                )
                else -> TranscriptList(transcript, state, agentId, agent?.cwd, canEdit = online && !running, active, commands, onOpenAgent)
            }
        }
        Composer(
            viewModel = viewModel,
            models = state.models,
            model = if (agent != null) agent.model else viewModel.newAgentModel ?: state.newAgentModel(tab),
            mode = tab?.mode,
            running = running,
            // A saved agent of another workspace is not in the state, but prompting it resumes it.
            enabled = online && (agentId != null || tab != null),
            dictate = state.voice?.dictation?.ready == true,
            onModel = { model ->
                if (agentId != null) {
                    commands.send(Command.SetModel(agentId, model))
                } else {
                    viewModel.newAgentModel = model
                }
            },
            onMode = { mode -> tab?.let { commands.send(Command.SetMode(mode, it.id)) } },
            onSend = { viewModel.send(tab?.id, onStarted, onError = { commands.report(it) }) },
            onStop = { agentId?.let { commands.send(Command.Cancel(it)) } },
            onError = commands::report,
        )
    }

    val picking = branch
    if (agentId != null && picking != null) {
        BranchSheet(
            branch = picking,
            agentId = agentId,
            api = active.api,
            onPick = { point ->
                branch = null
                when (picking) {
                    Branch.Rewind -> commands.send(Command.Rewind(agentId, point.after)) { viewModel.rewound(point.text) }
                    Branch.Fork -> commands.send(Command.Fork(agentId, point.after)) { reply ->
                        (reply as? ServerMessage.Ack)?.agent?.let(onOpenAgent)
                    }
                }
            },
            onDismiss = { branch = null },
        )
    }
}

/** Far enough to reach the end of the last row, however long it is. */
private const val TO_END = 1_000_000f

@Composable
private fun TranscriptList(
    transcript: TranscriptUi,
    state: DaemonState,
    agentId: String,
    cwd: String?,
    canEdit: Boolean,
    active: ActiveDaemon,
    commands: Commands,
    onOpenAgent: (String) -> Unit,
) {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // Follows the end while the user has not scrolled away from it.
    var pinned by remember { mutableStateOf(true) }
    LaunchedEffect(list) {
        snapshotFlow { list.isScrollInProgress }.filter { !it }.collect { pinned = !list.canScrollForward }
    }
    val size = transcript.items.size + if (transcript.draft != null) 1 else 0
    val growth = transcript.draft?.let { it.text.length + it.thinking.length } ?: 0
    LaunchedEffect(size, growth) {
        if (pinned && size > 0) {
            list.scrollToItem(size - 1)
            list.scrollBy(TO_END)
        }
    }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            state = list,
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            transcript.error?.let { error ->
                item(key = "error") { EventLine(stringResource(R.string.history_failed, error)) }
            }
            items(transcript.items, key = { it.key }, contentType = { it::class }) { item ->
                TranscriptRow(item, state, agentId, cwd, canEdit, active.files, commands, onOpenAgent)
            }
            transcript.draft?.let { draft ->
                item(key = "draft") { DraftRow(draft) }
            }
        }
        if (!pinned) {
            SmallFloatingActionButton(
                onClick = {
                    pinned = true
                    scope.launch {
                        list.scrollToItem((size - 1).coerceAtLeast(0))
                        list.scrollBy(TO_END)
                    }
                },
                containerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                elevation = FloatingActionButtonDefaults.elevation(0.dp, 0.dp, 0.dp, 0.dp),
                modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp),
            ) {
                Icon(Icons.Filled.KeyboardArrowDown, contentDescription = stringResource(R.string.jump_to_latest))
            }
        }
    }
}

@Composable
private fun TranscriptRow(
    item: TranscriptItem,
    state: DaemonState,
    agentId: String,
    cwd: String?,
    canEdit: Boolean,
    files: SharedFileStore,
    commands: Commands,
    onOpenAgent: (String) -> Unit,
) {
    val modifier = Modifier.fillMaxWidth()
    Box(modifier) {
        when (item) {
            is TranscriptItem.User -> UserRow(item)
            is TranscriptItem.Assistant -> AssistantRow(item)
            is TranscriptItem.Stopped -> StoppedRow(item.kept, enabled = canEdit) { keep ->
                commands.send(Command.KeepStopped(agentId, keep, item.entry))
            }
            is TranscriptItem.Thinking -> Disclosure(stringResource(R.string.thinking), firstLineOf(item.text), item.text)
            is TranscriptItem.Recalled -> Disclosure(stringResource(R.string.recalled_memories), firstLineOf(item.text), item.text)
            is TranscriptItem.Tool -> {
                val shared = item.call.shared
                // What send_to_user sent shows as the files; a pending or failed call as a tool.
                if (shared != null) {
                    SharedFilesRow(shared, files, onReport = commands::report)
                } else {
                    ToolRow(
                        call = item.call,
                        cwd = cwd,
                        answering = item.call.requestId in commands.answering,
                        onDecide = commands::approve,
                    )
                }
            }
            is TranscriptItem.Subagent -> {
                val child = item.call.child?.let { state.agents[it] }
                SubagentCard(
                    call = item.call,
                    child = child,
                    waiting = child != null && state.phase(child) == Phase.AwaitingApproval,
                    nested = child?.let { state.childrenOf(it.id).size } ?: 0,
                    onOpen = onOpenAgent,
                )
            }
            is TranscriptItem.Plan -> PlanCard(item)
            is TranscriptItem.Compacted -> Disclosure(stringResource(R.string.compacted), "", item.summary)
            is TranscriptItem.ModelChanged -> EventLine(stringResource(R.string.model_changed, item.model))
            is TranscriptItem.Notice -> NoticeRow(item)
            is TranscriptItem.TurnEnd -> TurnFooter(item.summary)
        }
    }
}

private fun firstLineOf(text: String) = truncate(firstLine(text), 120)
