import { ApiProperty, ApiPropertyOptional } from '@nestjs/swagger';
import {
  IsString,
  IsNumber,
  IsBoolean,
  IsOptional,
  Min,
  Max,
  MaxLength,
  IsHexColor,
} from 'class-validator';

/**
 * DTO for creating a new interest rate tier configuration.
 */
export class CreateTierInterestRateDto {
  @ApiProperty({
    description: 'Tier name (e.g., Bronze, Silver, Gold)',
    example: 'Gold',
  })
  @IsString()
  @MaxLength(100)
  tier_name: string;

  @ApiProperty({
    description: 'Description of tier benefits',
    example: 'Earn 1% bonus APY on balances over 10,000 XLM',
  })
  @IsString()
  description: string;

  @ApiProperty({
    description: 'Minimum balance in stroops to qualify for this tier',
    example: '100000000000',
  })
  @IsString()
  min_balance: string;

  @ApiPropertyOptional({
    description: 'Maximum balance in stroops for this tier (null for unlimited)',
    example: '500000000000',
  })
  @IsOptional()
  @IsString()
  max_balance?: string | null;

  @ApiProperty({
    description: 'Bonus APY percentage added to base rate',
    example: 1.0,
    minimum: 0,
    maximum: 100,
  })
  @IsNumber()
  @Min(0)
  @Max(100)
  bonus_apy: number;

  @ApiProperty({
    description: 'Multiplier applied to base rate (1.0 = 100%, 1.1 = 110%)',
    example: 1.1,
    minimum: 1.0,
    maximum: 5.0,
  })
  @IsNumber()
  @Min(1.0)
  @Max(5.0)
  rate_multiplier: number;

  @ApiProperty({
    description: 'Priority/order for tier (higher = better tier)',
    example: 3,
    minimum: 0,
  })
  @IsNumber()
  @Min(0)
  tier_priority: number;

  @ApiPropertyOptional({
    description: 'Badge color for UI display (hex code)',
    example: '#FFD700',
  })
  @IsOptional()
  @IsHexColor()
  badge_color?: string;

  @ApiPropertyOptional({
    description: 'Icon or emoji for UI display',
    example: '🥇',
  })
  @IsOptional()
  @IsString()
  @MaxLength(10)
  badge_icon?: string;

  @ApiPropertyOptional({
    description: 'Additional notes about this tier',
    example: 'Premium tier for high-value depositors',
  })
  @IsOptional()
  @IsString()
  notes?: string;
}

/**
 * DTO for updating an existing interest rate tier.
 */
export class UpdateTierInterestRateDto {
  @ApiPropertyOptional({
    description: 'Tier name',
    example: 'Platinum',
  })
  @IsOptional()
  @IsString()
  @MaxLength(100)
  tier_name?: string;

  @ApiPropertyOptional({
    description: 'Description of tier benefits',
  })
  @IsOptional()
  @IsString()
  description?: string;

  @ApiPropertyOptional({
    description: 'Minimum balance in stroops',
  })
  @IsOptional()
  @IsString()
  min_balance?: string;

  @ApiPropertyOptional({
    description: 'Maximum balance in stroops (null for unlimited)',
  })
  @IsOptional()
  @IsString()
  max_balance?: string | null;

  @ApiPropertyOptional({
    description: 'Bonus APY percentage',
    minimum: 0,
    maximum: 100,
  })
  @IsOptional()
  @IsNumber()
  @Min(0)
  @Max(100)
  bonus_apy?: number;

  @ApiPropertyOptional({
    description: 'Rate multiplier',
    minimum: 1.0,
    maximum: 5.0,
  })
  @IsOptional()
  @IsNumber()
  @Min(1.0)
  @Max(5.0)
  rate_multiplier?: number;

  @ApiPropertyOptional({
    description: 'Tier priority',
    minimum: 0,
  })
  @IsOptional()
  @IsNumber()
  @Min(0)
  tier_priority?: number;

  @ApiPropertyOptional({
    description: 'Whether this tier is active',
  })
  @IsOptional()
  @IsBoolean()
  is_active?: boolean;

  @ApiPropertyOptional({
    description: 'Badge color (hex code)',
  })
  @IsOptional()
  @IsHexColor()
  badge_color?: string;

  @ApiPropertyOptional({
    description: 'Badge icon or emoji',
  })
  @IsOptional()
  @IsString()
  @MaxLength(10)
  badge_icon?: string;

  @ApiPropertyOptional({
    description: 'Additional notes',
  })
  @IsOptional()
  @IsString()
  notes?: string;
}
