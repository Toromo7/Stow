import { ApiProperty, ApiPropertyOptional } from '@nestjs/swagger';

/**
 * Response DTO for a tier interest rate configuration.
 */
export class TierInterestRateDto {
  @ApiProperty({ description: 'Unique tier ID' })
  id: string;

  @ApiProperty({ description: 'Tier name', example: 'Gold' })
  tier_name: string;

  @ApiProperty({ description: 'Tier description' })
  description: string;

  @ApiProperty({
    description: 'Minimum balance in stroops',
    example: '100000000000',
  })
  min_balance: string;

  @ApiPropertyOptional({
    description: 'Maximum balance in stroops (null for unlimited)',
    example: '500000000000',
  })
  max_balance: string | null;

  @ApiProperty({ description: 'Bonus APY percentage', example: 1.0 })
  bonus_apy: string;

  @ApiProperty({ description: 'Rate multiplier', example: '1.1' })
  rate_multiplier: string;

  @ApiProperty({ description: 'Tier priority', example: 3 })
  tier_priority: number;

  @ApiProperty({ description: 'Whether tier is active' })
  is_active: boolean;

  @ApiPropertyOptional({ description: 'Badge color', example: '#FFD700' })
  badge_color: string | null;

  @ApiPropertyOptional({ description: 'Badge icon', example: '🥇' })
  badge_icon: string | null;

  @ApiPropertyOptional({ description: 'Additional notes' })
  notes: string | null;

  @ApiProperty({ description: 'Creation timestamp' })
  created_at: Date;

  @ApiProperty({ description: 'Last update timestamp' })
  updated_at: Date;
}

/**
 * Response DTO for user's current tier information.
 */
export class UserTierDto {
  @ApiProperty({ description: 'User account address' })
  user_account: string;

  @ApiProperty({ description: 'Current tier information', type: TierInterestRateDto })
  current_tier: TierInterestRateDto;

  @ApiProperty({ description: 'User current balance in stroops' })
  current_balance: string;

  @ApiProperty({ description: 'Effective bonus APY from tier' })
  effective_bonus_apy: string;

  @ApiProperty({ description: 'Effective rate multiplier from tier' })
  effective_multiplier: string;

  @ApiProperty({ description: 'When user reached this tier' })
  tier_reached_at: Date;

  @ApiProperty({ description: 'Days in current tier' })
  days_in_tier: number;

  @ApiPropertyOptional({
    description: 'Next tier information (if available)',
    type: TierInterestRateDto,
  })
  next_tier?: TierInterestRateDto | null;

  @ApiPropertyOptional({
    description: 'Balance needed to reach next tier (in stroops)',
  })
  balance_to_next_tier?: string | null;
}

/**
 * Response DTO for tier-adjusted interest rate calculation.
 */
export class TierAdjustedRateDto {
  @ApiProperty({ description: 'User account address' })
  user_account: string;

  @ApiProperty({ description: 'Base interest rate (APY %)', example: '5.5' })
  base_apy: string;

  @ApiProperty({ description: 'Tier bonus APY (%)', example: '1.0' })
  tier_bonus_apy: string;

  @ApiProperty({ description: 'Tier multiplier', example: '1.1' })
  tier_multiplier: string;

  @ApiProperty({
    description: 'Final effective APY after tier adjustments',
    example: '7.15',
  })
  effective_apy: string;

  @ApiProperty({ description: 'Current tier name', example: 'Gold' })
  tier_name: string;

  @ApiProperty({ description: 'User current balance' })
  current_balance: string;

  @ApiProperty({ description: 'Calculation timestamp' })
  calculated_at: Date;
}

/**
 * Response DTO for tier benefits comparison.
 */
export class TierBenefitsComparisonDto {
  @ApiProperty({ description: 'User account address' })
  user_account: string;

  @ApiProperty({ description: 'User current balance' })
  current_balance: string;

  @ApiProperty({ description: 'Current tier', type: TierInterestRateDto })
  current_tier: TierInterestRateDto;

  @ApiProperty({ description: 'All available tiers', type: [TierInterestRateDto] })
  all_tiers: TierInterestRateDto[];

  @ApiProperty({
    description: 'Projected APY for each tier',
    example: { Bronze: '5.5', Silver: '6.0', Gold: '7.15' },
  })
  projected_apy_by_tier: Record<string, string>;
}

/**
 * Response DTO for tier statistics.
 */
export class TierStatisticsDto {
  @ApiProperty({ description: 'Total number of tiers' })
  total_tiers: number;

  @ApiProperty({ description: 'Active tiers count' })
  active_tiers: number;

  @ApiProperty({ description: 'Total users with assigned tiers' })
  total_users_in_tiers: number;

  @ApiProperty({
    description: 'User distribution by tier',
    example: { Bronze: 150, Silver: 75, Gold: 25 },
  })
  users_per_tier: Record<string, number>;

  @ApiProperty({
    description: 'Average balance by tier',
    example: { Bronze: '50000000000', Silver: '150000000000' },
  })
  average_balance_per_tier: Record<string, string>;
}
