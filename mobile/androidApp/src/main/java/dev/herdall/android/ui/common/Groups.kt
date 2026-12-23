package dev.herdall.android.ui.common

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.herdall.android.ui.theme.herdallColors

/** Space between the screen edge and a group. */
val ScreenMargin = 16.dp

private val OuterCorner = 16.dp
private val InnerCorner = 4.dp

/** Gap between the segments of one group. */
val GroupGap = 2.dp

/** Material 3 segmented list: 16 dp outside, 4 dp between neighbours. */
fun groupShape(index: Int, count: Int): Shape {
    val top = if (index == 0) OuterCorner else InnerCorner
    val bottom = if (index == count - 1) OuterCorner else InnerCorner
    return RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom)
}

@Composable
fun SectionHeader(
    text: String,
    modifier: Modifier = Modifier,
    trailing: @Composable (() -> Unit)? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(start = ScreenMargin * 2, end = ScreenMargin, top = 20.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier
                .weight(1f)
                .semantics { heading() },
        )
        trailing?.invoke()
    }
}

/** Explanation under a group. */
@Composable
fun GroupFooter(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = ScreenMargin * 2, vertical = 8.dp),
    )
}

/** Lays segments out with the group gap and the screen margin. */
@Composable
fun Group(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = ScreenMargin),
        verticalArrangement = Arrangement.spacedBy(GroupGap),
        content = content,
    )
}

/** One segment. Pass [onClick] to make the whole segment a button. */
@Composable
fun GroupSegment(
    index: Int,
    count: Int,
    modifier: Modifier = Modifier,
    color: Color = herdallColors.card,
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    content: @Composable () -> Unit,
) {
    val shape = groupShape(index, count)
    if (onClick == null) {
        Surface(modifier = modifier.fillMaxWidth(), shape = shape, color = color, content = content)
    } else {
        Surface(
            onClick = onClick,
            enabled = enabled,
            modifier = modifier.fillMaxWidth(),
            shape = shape,
            color = color,
            content = content,
        )
    }
}

/** Title, optional second line and optional trailing content with the usual row padding. */
@Composable
fun RowContent(
    title: String,
    modifier: Modifier = Modifier,
    detail: String? = null,
    titleColor: Color = MaterialTheme.colorScheme.onSurface,
    leading: @Composable (() -> Unit)? = null,
    trailing: @Composable (() -> Unit)? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        leading?.invoke()
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = titleColor)
            if (!detail.isNullOrBlank()) {
                Text(
                    detail,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        trailing?.invoke()
    }
}

/** A segment that is one switch: the whole row toggles and TalkBack reads it as one control. */
@Composable
fun SwitchSegment(
    index: Int,
    count: Int,
    title: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    detail: String? = null,
) {
    GroupSegment(index, count) {
        RowContent(
            title = title,
            detail = detail,
            modifier = Modifier.toggleable(checked, role = Role.Switch, onValueChange = onCheckedChange),
            trailing = { Switch(checked = checked, onCheckedChange = null) },
        )
    }
}

/** Makes a segment one choice of a group. Wrap the group in [choiceGroup]. */
fun Modifier.choice(selected: Boolean, role: Role = Role.RadioButton, onClick: () -> Unit): Modifier =
    if (role == Role.Checkbox) {
        toggleable(value = selected, role = role) { onClick() }
    } else {
        selectable(selected = selected, role = role, onClick = onClick)
    }

fun Modifier.choiceGroup(): Modifier = selectableGroup()
