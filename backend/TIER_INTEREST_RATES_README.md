# Tiered Interest Rates - Quick Start

## What Is This?

A balance-based interest rate tier system that rewards users with higher balances. Users are automatically assigned to tiers based on their savings balance, earning bonus APY and rate multipliers on top of the base interest rate.

## Key Features

✅ **Automatic tier assignment** - Users are placed in tiers based on their balance
✅ **Bonus APY** - Each tier adds a flat bonus percentage to your interest rate
✅ **Rate multipliers** - Higher tiers multiply your base rate for compounding benefits
✅ **Tier upgrade/downgrade tracking** - Full audit trail of tier changes
✅ **Real-time recalculation** - Tiers update when balance changes significantly
✅ **Admin controls** - Create and manage custom tier structures

## Quick Setup

### 1. Run Migration

```bash
npm run migration:run
```

This creates three tables:
- `tier_interest_rates` - Tier configurations
- `user_balance_tiers` - User tier assignments
- `tier_interest_rate_history` - Tier change audit trail

### 2. Seed Initial Tier Configurations

```bash
psql $DATABASE_URL < backend/tier-interest-rates-seed.sql
```

Creates 5 pre-configured tiers:
- **Starter** (0-100 XLM) - No bonus, base rate only
- **Bronze** (100-1K XLM) - +0.25% bonus APY
- **Silver** (1K-10K XLM) - +0.5% bonus APY, 1.05x multiplier
- **Gold** (10K-100K XLM) - +1.0% bonus APY, 1.1x multiplier
- **Platinum** (100K+ XLM) - +2.0% bonus APY, 1.15x multiplier

### 3. Verify Setup

```bash
# View available tiers
curl http://localhost:3000/tier-interest-rates/tiers \
  -H "Authorization: Bearer YOUR_JWT"

# Check your current tier
curl http://localhost:3000/tier-interest-rates/my-tier \
  -H "Authorization: Bearer YOUR_JWT"
```

## How It Works

### Tier Assignment

Users are automatically assigned to tiers based on their balance:

```
Balance Range          → Tier
0 - 100 XLM           → Starter (🌱)
100 - 1,000 XLM       → Bronze (🥉)
1,000 - 10,000 XLM    → Silver (🥈)
10,000 - 100,000 XLM  → Gold (🥇)
100,000+ XLM          → Platinum (💎)
```

### Rate Calculation

Effective APY is calculated as:

```
Effective APY = (Base APY × Tier Multiplier) + Tier Bonus APY
```

**Example:** User in Gold tier with 5% base rate:
```
Base APY:        5.0%
Multiplier:      1.1  (Gold tier)
Bonus APY:       1.0% (Gold tier)

Calculation:     (5.0 × 1.1) + 1.0 = 6.5%
Effective APY:   6.5%
```

### Tier Comparison (Base Rate: 5.0%)

| Tier     | Balance Range  | Multiplier | Bonus APY | Effective APY |
|----------|---------------|------------|-----------|---------------|
| Starter  | 0-100 XLM     | 1.0        | 0.0%      | **5.0%**      |
| Bronze   | 100-1K XLM    | 1.0        | 0.25%     | **5.25%**     |
| Silver   | 1K-10K XLM    | 1.05       | 0.5%      | **5.75%**     |
| Gold     | 10K-100K XLM  | 1.1        | 1.0%      | **6.5%**      |
| Platinum | 100K+ XLM     | 1.15       | 2.0%      | **7.75%**     |

## API Endpoints

### Public/Protected Endpoints

#### List All Tiers
```http
GET /tier-interest-rates/tiers
```

View all available tier configurations with requirements and benefits.

**Query Parameters:**
- `active_only` (boolean) - Only show active tiers

**Response:**
```json
[
  {
    "id": "uuid",
    "tier_name": "Gold",
    "description": "Gold tier savers earn 1.0% bonus APY plus 1.1x multiplier",
    "min_balance": "100000000001",
    "max_balance": "1000000000000",
    "bonus_apy": "1.0",
    "rate_multiplier": "1.1",
    "tier_priority": 4,
    "badge_color": "#FFD700",
    "badge_icon": "🥇"
  }
]
```

#### Get My Current Tier
```http
GET /tier-interest-rates/my-tier
```

Get your current tier assignment, benefits, and progress to next tier.

**Response:**
```json
{
  "user_account": "GXXX...",
  "current_tier": {
    "tier_name": "Silver",
    "min_balance": "10000000001",
    "bonus_apy": "0.5",
    "rate_multiplier": "1.05"
  },
  "current_balance": "50000000000",
  "effective_bonus_apy": "0.5",
  "effective_multiplier": "1.05",
  "tier_reached_at": "2024-12-21T10:00:00Z",
  "days_in_tier": 15,
  "next_tier": {
    "tier_name": "Gold",
    "min_balance": "100000000001"
  },
  "balance_to_next_tier": "50000000001"
}
```

#### Get Tier-Adjusted Rate
```http
GET /tier-interest-rates/my-tier/adjusted-rate?base_apy=5.0
```

Calculate your effective interest rate with tier bonuses applied.

**Response:**
```json
{
  "user_account": "GXXX...",
  "base_apy": "5.0",
  "tier_bonus_apy": "0.5",
  "tier_multiplier": "1.05",
  "effective_apy": "5.75",
  "tier_name": "Silver",
  "current_balance": "50000000000",
  "calculated_at": "2024-12-21T12:00:00Z"
}
```

#### Compare Tier Benefits
```http
GET /tier-interest-rates/my-tier/benefits-comparison?base_apy=5.0
```

See how your rate would change in different tiers.

**Response:**
```json
{
  "user_account": "GXXX...",
  "current_balance": "50000000000",
  "current_tier": { "tier_name": "Silver" },
  "all_tiers": [...],
  "projected_apy_by_tier": {
    "Starter": "5.0",
    "Bronze": "5.25",
    "Silver": "5.75",
    "Gold": "6.5",
    "Platinum": "7.75"
  }
}
```

#### View Tier History
```http
GET /tier-interest-rates/my-tier/history?limit=50
```

See your tier change history and rate calculations.

**Response:**
```json
[
  {
    "id": "uuid",
    "tier_name": "Silver",
    "event_type": "tier_upgrade",
    "balance_at_calculation": "50000000000",
    "effective_apy": "5.75",
    "created_at": "2024-12-21T10:00:00Z",
    "notes": "Changed from Bronze to Silver"
  }
]
```

### Admin Endpoints

#### List All Tiers (Admin)
```http
GET /admin/tier-interest-rates/tiers
```

View all tier configurations including inactive ones.

#### Create Tier
```http
POST /admin/tier-interest-rates/tiers
Content-Type: application/json

{
  "tier_name": "Diamond",
  "description": "Elite tier for top savers",
  "min_balance": "10000000000000",
  "max_balance": null,
  "bonus_apy": 3.0,
  "rate_multiplier": 1.2,
  "tier_priority": 6,
  "badge_color": "#B9F2FF",
  "badge_icon": "💎"
}
```

#### Update Tier
```http
PUT /admin/tier-interest-rates/tiers/:tierId
Content-Type: application/json

{
  "bonus_apy": 3.5,
  "rate_multiplier": 1.25
}
```

#### Activate/Deactivate Tier
```http
POST /admin/tier-interest-rates/tiers/:tierId/activate
POST /admin/tier-interest-rates/tiers/:tierId/deactivate
```

#### Delete Tier
```http
DELETE /admin/tier-interest-rates/tiers/:tierId
```

**Note:** If users are assigned to this tier, it will be deactivated instead of deleted.

#### Get Tier Statistics
```http
GET /admin/tier-interest-rates/statistics
```

**Response:**
```json
{
  "total_tiers": 5,
  "active_tiers": 5,
  "total_users_in_tiers": 1250,
  "users_per_tier": {
    "Starter": 500,
    "Bronze": 350,
    "Silver": 250,
    "Gold": 125,
    "Platinum": 25
  },
  "average_balance_per_tier": {
    "Starter": "50000000",
    "Bronze": "5000000000",
    "Silver": "50000000000",
    "Gold": "500000000000",
    "Platinum": "5000000000000"
  }
}
```

## Integration Points

### After Deposits/Withdrawals

```typescript
// In SavingsService or balance update handler
await this.interestRateService.updateUserTierOnBalanceChange(userAddress);
```

This automatically:
1. Checks user's new balance
2. Determines appropriate tier
3. Updates tier assignment if changed
4. Logs tier upgrade/downgrade events

### Calculate User's Effective Rate

```typescript
// Get tier-adjusted rate for a user
const rateInfo = await this.interestRateService.calculateTierAdjustedRate(
  userAddress,
);

console.log(`Base: ${rateInfo.base_apy}%`);
console.log(`Tier: ${rateInfo.tier_name}`);
console.log(`Effective: ${rateInfo.effective_apy}%`);
```

### Display in UI

```typescript
// Get current rate with tier info
const rateWithTier = await this.interestRateService.getCurrentRateForUser(
  userAddress,
);

// Show to user:
// - Base APY: 5.00%
// - Your tier: Gold (🥇)
// - Tier bonus: +1.0% APY + 1.1x multiplier
// - Your effective APY: 6.50%
```

## Tier Change Events

### Event Types

1. **tier_assignment** - Initial tier assignment
2. **tier_upgrade** - User moved to higher tier
3. **tier_downgrade** - User moved to lower tier
4. **rate_calculation** - Regular rate calculation with tier

### Automatic Triggers

Tiers are recalculated when:
- User makes a deposit
- User makes a withdrawal
- Interest is accrued to balance
- Admin manually triggers recalculation

## Best Practices

### 1. Tier Structure Design

**Balance Ranges:**
- Create distinct ranges that encourage growth
- Avoid overlapping ranges
- Consider your user distribution

**Bonuses:**
- Start small (0.25% for entry tiers)
- Scale up for higher tiers (1-2% for top tiers)
- Use multipliers sparingly (1.05-1.15 range)

**Example Good Structure:**
```
Tier 1: 0-100 → Base only
Tier 2: 100-1K → +0.25%
Tier 3: 1K-10K → +0.5% + 1.05x
Tier 4: 10K-100K → +1.0% + 1.1x
Tier 5: 100K+ → +2.0% + 1.15x
```

### 2. Communication

- Display tier requirements prominently
- Show users how much they need to reach next tier
- Notify users when they upgrade tiers
- Explain the benefits clearly

### 3. Monitoring

```typescript
// Check tier distribution
const stats = await tierService.getTierStatistics();

// Look for:
// - Are users concentrated in one tier?
// - Are higher tiers unreachable?
// - Are tier thresholds too close?
```

### 4. Rate Impact

Calculate the impact before changes:

```typescript
// Project rates at different balances
for (const balance of [100, 1000, 10000, 100000]) {
  const tier = await tierService.determineTierForBalance(
    (balance * 10_000_000).toString(),
  );
  console.log(`${balance} XLM → ${tier.tier_name}`);
}
```

## Examples

### Creating a New Tier

```typescript
// Create "Diamond" tier for ultra-high balances
await tierService.createTier({
  tier_name: 'Diamond',
  description: 'Ultra-premium tier for balances over 1M XLM',
  min_balance: (1_000_000 * 10_000_000).toString(),
  max_balance: null,
  bonus_apy: 3.0,
  rate_multiplier: 1.25,
  tier_priority: 6,
  badge_color: '#B9F2FF',
  badge_icon: '💎',
  notes: 'Elite tier launched Dec 2024',
});
```

### Checking User's Tier Benefits

```typescript
const userTier = await tierService.getUserTier(userAddress);

console.log(`Current Tier: ${userTier.current_tier.tier_name}`);
console.log(`Balance: ${userTier.current_balance} stroops`);
console.log(`Bonus APY: ${userTier.effective_bonus_apy}%`);
console.log(`Multiplier: ${userTier.effective_multiplier}x`);

if (userTier.next_tier) {
  console.log(`Next Tier: ${userTier.next_tier.tier_name}`);
  console.log(`Need: ${userTier.balance_to_next_tier} more stroops`);
}
```

### Tier Upgrade Notification

```typescript
// After balance change
const previousTier = await tierRepo.findOne({ where: { user_account } });
await interestRateService.updateUserTierOnBalanceChange(userAccount);
const newTier = await tierRepo.findOne({ where: { user_account } });

if (newTier.tier_id !== previousTier?.tier_id) {
  // Send notification
  await notificationService.send({
    user: userAccount,
    type: 'tier_upgrade',
    title: `Congratulations! You've reached ${newTier.tier.tier_name} tier!`,
    message: `You now earn ${newTier.effective_bonus_apy}% bonus APY`,
  });
}
```

## File Structure

```
backend/src/interest-rates/
├── entities/
│   ├── tier-interest-rate.entity.ts           # Tier configurations
│   ├── user-balance-tier.entity.ts            # User tier assignments
│   └── tier-interest-rate-history.entity.ts   # Audit trail
├── services/
│   ├── tier-interest-rate.service.ts          # Tier management
│   └── interest-rate.service.ts               # Integrates tiers
├── dto/
│   ├── tier-interest-rate.dto.ts              # Request DTOs
│   └── tier-interest-rate-response.dto.ts     # Response DTOs
├── tier-interest-rates.controller.ts          # Public API
└── admin/
    └── tier-interest-rates-admin.controller.ts # Admin API

backend/
├── TIER_INTEREST_RATES_README.md              # This file
├── TIER_INTEREST_RATES_GUIDE.md               # Complete guide
├── tier-interest-rates-seed.sql               # Initial data
└── src/migrations/
    └── 1734800000000-CreateTierInterestRatesEntities.ts
```

## Testing the System

### Manual Test

```bash
# 1. View tiers
curl http://localhost:3000/tier-interest-rates/tiers \
  -H "Authorization: Bearer USER_JWT"

# 2. Check your tier
curl http://localhost:3000/tier-interest-rates/my-tier \
  -H "Authorization: Bearer USER_JWT"

# 3. See tier-adjusted rate
curl "http://localhost:3000/tier-interest-rates/my-tier/adjusted-rate?base_apy=5.0" \
  -H "Authorization: Bearer USER_JWT"

# 4. Compare benefits
curl "http://localhost:3000/tier-interest-rates/my-tier/benefits-comparison?base_apy=5.0" \
  -H "Authorization: Bearer USER_JWT"

# 5. View history
curl http://localhost:3000/tier-interest-rates/my-tier/history \
  -H "Authorization: Bearer USER_JWT"
```

## Troubleshooting

### User not assigned to any tier
- Check if user has a balance record
- Verify at least one tier is active
- Call `updateUserTier(userAccount)` manually

### Tier not updating after balance change
- Ensure `updateUserTierOnBalanceChange` is called
- Check tier min/max balance ranges don't overlap
- Verify balance is within expected ranges

### Rate calculation seems wrong
- Verify formula: (base × multiplier) + bonus
- Check both bonus_apy and rate_multiplier
- Review tier assignment is correct

## Next Steps

1. ✅ Run migration and seed data
2. ✅ Verify tiers are created
3. ✅ Test tier assignment with different balances
4. ✅ Integrate tier update into deposit/withdrawal flows
5. ✅ Display tier info in frontend
6. ✅ Monitor tier distribution over first month
7. ✅ Adjust tier thresholds if needed

## Support

- **Complete Reference:** TIER_INTEREST_RATES_GUIDE.md
- **API Documentation:** Swagger/OpenAPI at `/api`
- **Questions:** Check integration examples above

---

**Status:** Production-ready ✅
