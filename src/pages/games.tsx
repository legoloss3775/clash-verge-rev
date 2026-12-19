import {
  AddRounded,
  DeleteOutlineRounded,
  RefreshRounded,
  SportsEsportsOutlined,
} from '@mui/icons-material'
import {
  Alert,
  Box,
  Button,
  ButtonGroup,
  FormControlLabel,
  IconButton,
  Stack,
  Typography,
} from '@mui/material'
import { open } from '@tauri-apps/plugin-dialog'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'

import {
  BaseEmpty,
  BaseLoading,
  BasePage,
  BaseSearchBox,
  Switch,
} from '@/components/base'
import { ProfileBox } from '@/components/profile/profile-box'
import { useClashModeController } from '@/hooks/use-clash-mode-controller'
import { usePageSearch } from '@/hooks/use-page-search'
import type { GameAction, GameCard } from '@/services/bindings'
import { changeGames, useCover, useGames } from '@/services/games'

interface ItemProps {
  game: GameCard
  busy: boolean
  update: (action: GameAction) => Promise<void>
  pick: (root?: string | null) => Promise<void>
}

function GameItem({ game, busy, update, pick }: ItemProps) {
  const { t } = useTranslation()
  const { path, root, direct, available } = game
  const { data: cover } = useCover(game.artwork ? root : null)
  const missing = path && !available
  return (
    <ProfileBox aria-selected={direct} sx={{ cursor: 'default', minWidth: 0 }}>
      <Stack direction="row" spacing={1.5} sx={{ alignItems: 'center' }}>
        {cover ? (
          <Box
            component="img"
            loading="lazy"
            src={cover}
            alt=""
            sx={{
              width: 36,
              height: 48,
              borderRadius: '4px',
              objectFit: 'cover',
            }}
          />
        ) : (
          <SportsEsportsOutlined
            sx={{
              width: 36,
              height: 48,
              color: direct ? 'primary.main' : 'text.secondary',
            }}
          />
        )}
        <Box sx={{ minWidth: 0, flex: 1 }}>
          <Typography
            component="h2"
            noWrap
            title={game.name}
            sx={{ fontSize: 14, fontWeight: 600 }}
          >
            {game.name}
          </Typography>
          <Typography
            component="div"
            variant="caption"
            noWrap
            title={path ?? root ?? ''}
            color={missing ? 'warning.main' : 'text.secondary'}
          >
            {missing
              ? t('layout.games.missing')
              : (path?.split('\\').pop() ?? root)}
          </Typography>
        </Box>
        {path && (!root || missing) && (
          <IconButton
            title={t('layout.games.forget')}
            size="small"
            disabled={busy}
            onClick={() => update({ type: 'forget', path })}
          >
            <DeleteOutlineRounded fontSize="small" />
          </IconButton>
        )}
      </Stack>
      <Stack
        direction="row"
        sx={{
          mt: 1,
          minHeight: 32,
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        {path && (available || direct) ? (
          <FormControlLabel
            labelPlacement="start"
            sx={{ m: 0, width: '100%', justifyContent: 'space-between' }}
            label={
              <Typography variant="body2">
                {t('layout.games.bypass')}
              </Typography>
            }
            control={
              <Switch
                disabled={busy}
                checked={direct}
                slotProps={{ input: { 'aria-label': game.name } }}
                onChange={(_, value) =>
                  update({ type: 'select', path, direct: value })
                }
              />
            }
          />
        ) : (
          <Button
            size="small"
            variant="outlined"
            disabled={busy}
            onClick={() => pick(root)}
          >
            {t('layout.games.choose')}
          </Button>
        )}
      </Stack>
      {path && game.ignored && (
        <Button
          size="small"
          disabled={busy}
          onClick={() => update({ type: 'select', path, direct: false })}
        >
          {t('layout.games.restore')}
        </Button>
      )}
    </ProfileBox>
  )
}

export default function GamesPage() {
  const { t } = useTranslation()
  const { data, error, isPending, refetch } = useGames()
  const { currentMode } = useClashModeController()
  const { match, searchState, onSearch } = usePageSearch('games')
  const [onlyDirect, setOnlyDirect] = useState(false)
  const [busy, setBusy] = useState(false)
  const games = data?.games ?? []
  const selected = games.filter((game) => game.direct)
  const shown = (onlyDirect ? selected : games).filter(
    (game) => match(game.name) || (!!game.path && match(game.path)),
  )
  async function update(action: GameAction) {
    setBusy(true)
    try {
      await changeGames(action)
    } catch {
      await refetch()
    } finally {
      setBusy(false)
    }
  }
  async function pick(root?: string | null) {
    const path = await open({
      title: t('layout.games.select'),
      defaultPath: root ?? undefined,
      multiple: false,
      filters: [{ name: 'Windows', extensions: ['exe'] }],
    })
    if (path) await update({ type: 'select', path, direct: true })
  }
  return (
    <BasePage
      full
      title={t('layout.components.navigation.tabs.games')}
      header={
        <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
          <IconButton
            size="small"
            color="inherit"
            disabled={busy}
            title={t('layout.games.scan')}
            onClick={() => update({ type: 'scan' })}
          >
            <RefreshRounded />
          </IconButton>
          <ButtonGroup size="small">
            <Button
              variant={onlyDirect ? 'outlined' : 'contained'}
              onClick={() => setOnlyDirect(false)}
            >
              {t('layout.games.all')} ({games.length})
            </Button>
            <Button
              variant={onlyDirect ? 'contained' : 'outlined'}
              onClick={() => setOnlyDirect(true)}
            >
              {t('layout.games.direct')} ({selected.length})
            </Button>
          </ButtonGroup>
        </Stack>
      }
      contentStyle={{ height: '100%', overflow: 'auto' }}
    >
      <Stack
        direction="row"
        spacing={1}
        sx={{ pt: 1, mb: 0.5, mx: '10px', alignItems: 'center' }}
      >
        <BaseSearchBox
          placeholder={t('layout.games.search')}
          defaultValue={searchState.text}
          {...searchState}
          onSearch={onSearch}
        />
        <Button
          size="small"
          variant="contained"
          sx={{ borderRadius: '6px', whiteSpace: 'nowrap', flexShrink: 0 }}
          startIcon={<AddRounded />}
          disabled={busy}
          onClick={() => pick()}
        >
          {t('layout.games.add')}
        </Button>
      </Stack>
      <Stack spacing={1} sx={{ mx: '10px', pb: 1.5 }}>
        <FormControlLabel
          sx={{ m: 0, px: 0.5, py: 0.75, justifyContent: 'space-between' }}
          labelPlacement="start"
          label={t('layout.games.prompts')}
          control={
            <Switch
              disabled={busy || !data}
              checked={data?.prompts ?? false}
              onChange={(_, enabled) => update({ type: 'prompts', enabled })}
            />
          }
        />
        {currentMode && currentMode !== 'rule' && (
          <Alert severity="warning">{t('layout.games.mode')}</Alert>
        )}
        {error && <Alert severity="error">{t('layout.games.error')}</Alert>}
        {isPending && <BaseLoading />}
        {!isPending && !error && !shown.length && (
          <Box sx={{ py: 6 }}>
            <BaseEmpty
              textKey={
                games.length ? 'layout.games.none' : 'layout.games.empty'
              }
              extra={
                !games.length && (
                  <Typography variant="body2">
                    {t('layout.games.hint')}
                  </Typography>
                )
              }
            />
          </Box>
        )}
        <Box
          sx={{
            display: 'grid',
            gap: 1,
            px: 0.5,
            gridTemplateColumns:
              'repeat(auto-fill, minmax(min(100%, clamp(260px, calc((100% - 24px) / 4), 480px)), 1fr))',
          }}
        >
          {shown.map((game) => (
            <GameItem
              key={game.path ?? game.root}
              game={game}
              busy={busy}
              update={update}
              pick={pick}
            />
          ))}
        </Box>
        <Typography variant="caption" color="text.secondary" sx={{ px: 0.5 }}>
          {t('layout.games.help')}
        </Typography>
      </Stack>
    </BasePage>
  )
}
