package dev.herdall.android.ui.common

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ArrowUpward
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import dev.herdall.android.R
import dev.herdall.android.ui.theme.herdallColors

/** A round text field that grows with its text. [trailing] sits inside, at the end. */
@Composable
fun PillField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    singleLine: Boolean = false,
    focusRequester: FocusRequester = remember { FocusRequester() },
    keyboardOptions: KeyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    leading: @Composable (() -> Unit)? = null,
    trailing: @Composable (() -> Unit)? = null,
) {
    // Text that comes from a suggestion or from dictation puts the cursor behind it.
    var field by remember { mutableStateOf(TextFieldValue(value, TextRange(value.length))) }
    val shown = if (field.text == value) field else TextFieldValue(value, TextRange(value.length))
    Surface(modifier, shape = ActionShape, color = MaterialTheme.colorScheme.surfaceContainerHighest) {
        Row(
            Modifier.heightIn(min = ActionHeight),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (leading != null) {
                Spacer(Modifier.width(16.dp))
                leading()
            }
            BasicTextField(
                value = shown,
                onValueChange = {
                    field = it
                    if (it.text != value) onValueChange(it.text)
                },
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                cursorBrush = SolidColor(herdallColors.link),
                singleLine = singleLine,
                maxLines = if (singleLine) 1 else 6,
                keyboardOptions = keyboardOptions,
                keyboardActions = keyboardActions,
                modifier = Modifier
                    .weight(1f)
                    .focusRequester(focusRequester)
                    // A description would be read instead of the text, so it is there only without one.
                    .semantics { if (value.isEmpty()) contentDescription = placeholder },
                decorationBox = { innerField ->
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = ActionHeight)
                            .padding(
                                start = if (leading == null) 18.dp else 12.dp,
                                end = if (trailing == null) 18.dp else 0.dp,
                                top = 14.dp,
                                bottom = 14.dp,
                            ),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        if (value.isEmpty()) {
                            Text(
                                placeholder,
                                style = MaterialTheme.typography.bodyLarge,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.clearAndSetSemantics {},
                            )
                        }
                        innerField()
                    }
                },
            )
            if (trailing != null) {
                trailing()
                Spacer(Modifier.width(4.dp))
            }
        }
    }
}

/**
 * The box at the bottom of a session: text, dictation and send. While [busy] nothing can be sent.
 * Sending an empty box only moves the cursor into it. Without [onSend] another button sends the text.
 * [owner] is the session or request the text is for.
 */
@Composable
fun MessageField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    owner: Any?,
    modifier: Modifier = Modifier,
    busy: Boolean = false,
    enabled: Boolean = true,
    onSend: ((String) -> Unit)?,
) {
    val focus = remember { FocusRequester() }
    val voice = rememberOnDeviceVoiceDictator(owner, onTranscript = onValueChange)
    fun send() {
        val text = value.trim()
        if (busy) return
        if (text.isEmpty()) {
            focus.requestFocus()
        } else {
            voice.stop()
            onSend?.invoke(text)
        }
    }
    Column(modifier) {
        voice.errorMessage?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier
                    .padding(horizontal = 8.dp, vertical = 8.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        Row(verticalAlignment = Alignment.Bottom) {
            PillField(
                value = value,
                onValueChange = onValueChange,
                placeholder = placeholder,
                focusRequester = focus,
                keyboardOptions = KeyboardOptions(
                    capitalization = KeyboardCapitalization.Sentences,
                    imeAction = ImeAction.Default,
                ),
                trailing = { VoiceDictationButton(voice, value) },
                modifier = Modifier.weight(1f),
            )
            if (onSend == null) return@Row
            Spacer(Modifier.width(8.dp))
            FilledIconButton(
                onClick = ::send,
                enabled = enabled,
                modifier = Modifier.size(ActionHeight),
                shape = CircleShape,
                colors = IconButtonDefaults.filledIconButtonColors(),
            ) {
                if (busy) {
                    CircularProgressIndicator(
                        Modifier.size(22.dp),
                        color = MaterialTheme.colorScheme.onPrimary,
                        strokeWidth = 2.dp,
                    )
                } else {
                    Icon(Icons.Outlined.ArrowUpward, contentDescription = stringResource(R.string.action_send))
                }
            }
        }
    }
}
