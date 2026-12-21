import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { InterestRateConfig } from './entities/interest-rate-config.entity';
import { InterestRateHistory } from './entities/interest-rate-history.entity';
import { OracleData } from './entities/oracle-data.entity';
import { TierInterestRate } from './entities/tier-interest-rate.entity';
import { UserBalanceTier } from './entities/user-balance-tier.entity';
import { TierInterestRateHistory } from './entities/tier-interest-rate-history.entity';
import { Balance } from '../savings/entities/balance.entity';
import { InterestRateService } from './services/interest-rate.service';
import { RateCalculatorService } from './services/rate-calculator.service';
import { TierInterestRateService } from './services/tier-interest-rate.service';
import { InterestRatesController } from './interest-rates.controller';
import { InterestRatesAdminController } from './admin/interest-rates-admin.controller';
import { TierInterestRatesController } from './tier-interest-rates.controller';
import { TierInterestRatesAdminController } from './admin/tier-interest-rates-admin.controller';

@Module({
  imports: [
    TypeOrmModule.forFeature([
      InterestRateConfig,
      InterestRateHistory,
      OracleData,
      TierInterestRate,
      UserBalanceTier,
      TierInterestRateHistory,
      Balance,
    ]),
  ],
  controllers: [
    InterestRatesController,
    InterestRatesAdminController,
    TierInterestRatesController,
    TierInterestRatesAdminController,
  ],
  providers: [
    InterestRateService,
    RateCalculatorService,
    TierInterestRateService,
  ],
  exports: [
    InterestRateService,
    RateCalculatorService,
    TierInterestRateService,
  ],
})
export class InterestRatesModule {}
