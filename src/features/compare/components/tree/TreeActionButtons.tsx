import React from 'react';
import { Check, AlertTriangle } from 'lucide-react';
import { TreeNode, PlannedAction, DirectoryActionType } from '../../../../types';
import { Tooltip } from '../../../../components/common/Tooltip';
import {
  resolveDirectoryActionConfigs,
  resolveFileActionConfigs,
} from '../../utils/actionButtonResolvers';
import { ActionIconButton } from './ActionIconButton';

interface TreeActionButtonsProps {
  node: TreeNode;
  action: PlannedAction;
  activeDirAction?: DirectoryActionType;
  existsInA: boolean;
  existsInB: boolean;
  onSetAction: (act: PlannedAction) => void;
  onSetDirectoryAction?: (actionType: DirectoryActionType) => void;
  onOpenDiff: () => void;
}

export const TreeActionButtons: React.FC<TreeActionButtonsProps> = React.memo(({
  node,
  action,
  activeDirAction,
  existsInA,
  existsInB,
  onSetAction,
  onSetDirectoryAction,
  onOpenDiff,
}) => {
  if (node.diff_kind.type === 'Identical') {
    return (
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', width: '100%' }}>
        <Check size={12} style={{ color: 'var(--status-success)', opacity: 0.6 }} />
      </div>
    );
  }

  if (node.diff_kind.type === 'TypeConflict') {
    return (
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', width: '100%' }}>
        <Tooltip
          content="Type Conflict: File vs Directory at the same path (resolve manually)"
          position="top"
        >
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: '4px',
              fontSize: '10px',
              fontWeight: 600,
              padding: '2px 6px',
              borderRadius: '4px',
              background: 'var(--status-danger-light)',
              color: 'var(--status-danger)',
              cursor: 'default',
            }}
          >
            <AlertTriangle size={11} />
            Conflict
          </span>
        </Tooltip>
      </div>
    );
  }

  const buttonConfigs = node.is_dir
    ? resolveDirectoryActionConfigs(
        node,
        activeDirAction,
        existsInA,
        existsInB,
        onSetDirectoryAction,
        onOpenDiff
      )
    : resolveFileActionConfigs(
        node,
        action,
        existsInA,
        existsInB,
        onSetAction,
        onOpenDiff
      );

  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        gap: '3px',
        width: '100%',
      }}
    >
      {buttonConfigs.map((config) => (
        <ActionIconButton key={config.key} config={config} />
      ))}
    </div>
  );
});
